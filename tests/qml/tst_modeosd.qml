import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "ListeningModeOsd"

    Pods.Bridge { id: bridge }
    Pods.ModeOsd { id: osd; api: bridge }
    SignalSpy { id: messages; target: osd; signalName: "show" }
    SignalSpy { id: volumeMessages; target: osd; signalName: "showVolume" }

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

    function quietReport(mode, updates) {
        report(mode, updates)
        // A subsequent session change would cancel the queued announcement.
        wait(0)
        compare(messages.count, 0)
    }

    function test_confirmed_changes() {
        quietReport(4)
        for (const state of ["sent", "unconfirmed"]) {
            const pendingEdits = {mode: {value: 3, state}}
            quietReport(4, {device: {settings: {mode: 4}, pendingEdits}})
        }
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
        volumeMessages.clear()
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

    function test_conversation_awareness() {
        const settings = (mode, conversation) => ({device: {settings: {mode, conversation}}})
        report(3, settings(3, undefined))
        report(3, settings(3, 0))
        report(3, {device: {settings: {mode: 3, conversation: 0},
                            pendingEdits: {conversation: {value: 1, state: "sent"}}}})
        wait(10)
        compare(messages.count, 0)
        report(3, settings(3, 1))
        tryCompare(messages, "count", 1)
        compare(messages.signalArguments[0][0], "Conversation Awareness on")
        report(3, Object.assign(settings(3, 0), {language: 2}))
        tryCompare(messages, "count", 2)
        compare(messages.signalArguments[1][0], "Rilevamento conversazione disattivato")
        // A profile can change both. The mode is the one to show.
        report(2, settings(2, 1))
        tryCompare(messages, "count", 3)
        compare(messages.signalArguments[2][0], "Noise Cancellation")
        report(2, Object.assign(settings(2, 0), {current: "max"}))
        report(2, Object.assign(settings(2, 1), {current: "max", osd: false}))
        wait(10)
        compare(messages.count, 3)
    }

    // The notice is the only answer to a press, so the setting cannot hide it.
    function test_microphone_mute() {
        const mute = (hdMicMuted, updates = {}) =>
            report(3, Object.assign({osd: false, hdMicMuted}, updates))
        for (const muted of [undefined, false, false, true, true, undefined]) mute(muted)
        tryCompare(messages, "count", 1)
        compare(Array.from(messages.signalArguments[0]), ["Microphone muted", "microphone-sensitivity-muted"])
        // An app that reopens its input can still be muted.
        mute(true, {language: 2})
        tryCompare(messages, "count", 2)
        compare(messages.signalArguments[1][0], "Microfono silenziato")
        mute(false)
        tryCompare(messages, "count", 3)
        compare(Array.from(messages.signalArguments[2]), ["Microphone unmuted", "audio-input-microphone"])
        // Another pair or a widget that just started has nothing new to say.
        mute(true, {current: "max"})
        wait(10)
        compare(messages.count, 3)
    }

    function test_microphone_notice_takes_priority_data() {
        return [
            {tag: "mode", muted: true, mode: 2, conversation: 0},
            {tag: "conversation", muted: false, mode: 3, conversation: 1}
        ]
    }

    // Wait can deliver a press and a settings change in one snapshot.
    function test_microphone_notice_takes_priority(data) {
        const change = (hdMicMuted, mode, conversation) =>
            report(mode, {hdMicMuted, device: {settings: {mode, conversation}}})
        change(!data.muted, 3, 0)
        change(data.muted, data.mode, data.conversation)
        change(data.muted, data.mode, data.conversation)
        wait(10)
        compare(messages.count, 1)
        compare(messages.signalArguments[0][0], data.muted ? "Microphone muted" : "Microphone unmuted")
        change(data.muted, 4, data.conversation)
        tryCompare(messages, "count", 2)
        compare(messages.signalArguments[1][0], "Adaptive")
    }

    function test_service_loss_cancels_queued_notice() {
        report(3, {hdMicMuted: false})
        report(3, {hdMicMuted: true})
        bridge.state = {}
        wait(10)
        compare(messages.count, 0)
    }

    function test_microphone_notice_belongs_to_session_data() {
        return [
            {tag: "switch", next: {current: "max", revision: 12}},
            {tag: "restart", next: {revision: 1}},
            {tag: "reconnect", next: {revision: 15, sessionRevision: 14}}
        ]
    }

    function test_microphone_notice_belongs_to_session(data) {
        report(3, {hdMicMuted: false, revision: 10})
        report(3, {hdMicMuted: true, revision: 11})
        report(3, data.next)
        wait(10)
        compare(messages.count, 0)
        report(3, Object.assign({}, data.next, {hdMicMuted: true, revision: data.next.revision + 1}))
        tryCompare(messages, "count", 1)
        compare(messages.signalArguments[0][0], "Microphone muted")
    }

    function test_late_conversation_reading_data() {
        return [{tag: "current", edits: (value, state) => ({pendingEdits: {conversation: {value, state}}})},
                {tag: "older service", edits: value => ({sent: {conversation: value}})}]
    }
    // On, then Off: a late On answers the first choice while Off is still on its way.
    function test_late_conversation_reading(data) {
        const change = (conversation, edits, updates = {}) =>
            report(3, Object.assign({device: Object.assign({settings: {mode: 3, conversation}}, edits)}, updates))
        change(0)
        change(0, data.edits(0, "sent"))
        change(1, data.edits(0, "sent"))
        change(1, data.edits(0, "unconfirmed"))
        change(0)
        wait(10)
        compare(messages.count, 0)
        // Another pair's last value says nothing about this one.
        change(0, data.edits(1, "sent"), {current: "max"})
        change(1, {}, {current: "max"})
        wait(10)
        compare(messages.count, 0)
        change(0, {}, {current: "max"})
        tryCompare(messages, "count", 1)
    }

    function test_late_mode_reading_data() {
        return [
            {tag: "sent", state: "sent"},
            {tag: "unconfirmed", state: "unconfirmed"},
            {tag: "older service", pending: 4}
        ]
    }

    function test_late_mode_reading(data) {
        report(2)
        // Transparency expired. Its Reading arrives while Adaptive is still on the way.
        const pendingEdits = data.state ? {mode: {value: 4, state: data.state}} : undefined
        const late = {pending: data.pending, device: {settings: {mode: 3}, pendingEdits}}
        report(3, late)
        wait(10)
        compare(messages.count, 0)
        report(4)
        tryCompare(messages, "count", 1)
        compare(messages.signalArguments[0][0], "Adaptive")

        // A reconnect hidden by Wait has no previous confirmed mode to compare against.
        report(3, Object.assign({sessionRevision: 2}, late))
        report(2, {sessionRevision: 2})
        wait(10)
        compare(messages.count, 1)
    }

    function test_no_osd_on_connect_or_when_disabled() {
        quietReport(3)
        quietReport(1, {osd: false})
        quietReport(1)
        quietReport(4, {current: "max"})
        quietReport(2)
        quietReport(0, {status: "offline"})
        quietReport(4)
        quietReport(undefined)
        quietReport(1)
    }

    function duringSpeech(mode, volume, updates = {}) {
        report(mode, Object.assign({
            default_output: true, volume, duck: 25, duckMode: 0,
            device: {settings: {mode, conversation: 1}}
        }, updates))
    }

    function test_conversation_volume_osd() {
        duringSpeech(4, 50)
        duringSpeech(4, 38)
        duringSpeech(3, 38)
        wait(350)
        compare(messages.count, 0)
        duringSpeech(3, 25)
        duringSpeech(2, 25)
        wait(350)
        const restored = Date.now()
        duringSpeech(2, 50, {language: 2})
        tryCompare(messages, "count", 1)
        verify(Date.now() - restored >= 1600, "the last volume change restarts Plasma's OSD")
        compare(messages.signalArguments[0][0], "Riduzione del rumore")
        compare(volumeMessages.count, 0)
    }

    function test_mode_before_first_volume_reading() {
        duringSpeech(4, 50)
        duringSpeech(2, 50)
        wait(150)
        duringSpeech(3, 50)
        wait(150)
        duringSpeech(3, 44)
        wait(350)
        compare(messages.count, 0)
        tryCompare(messages, "count", 1)
        compare(messages.signalArguments[0][0], "Transparency")
    }

    function test_other_output_does_not_delay_mode() {
        duringSpeech(4, 50, {default_output: false})
        duringSpeech(3, 38, {default_output: false})
        compare(osd.modeNotice.interval, 0)
        tryCompare(messages, "count", 1)
    }

    function test_panel_volume_at_limit_extends_delay() {
        duringSpeech(4, 50)
        duringSpeech(3, 100)
        wait(350)
        const scrolled = Date.now()
        bridge.volumeFeedback(100, false)
        compare(volumeMessages.count, 1)
        tryCompare(messages, "count", 1)
        verify(Date.now() - scrolled >= 1600)
    }

    function test_pending_mode_returns_to_confirmed() {
        duringSpeech(4, 50)
        duringSpeech(3, 38)
        duringSpeech(3, 25, {pending: 2})
        verify(!osd.modeNotice.running)
        duringSpeech(3, 25, {device: {settings: {mode: 2, conversation: 1},
            pendingEdits: {mode: {value: 2, state: "sent"}}}})
        verify(!osd.modeNotice.running)
        duringSpeech(3, 25)
        tryCompare(messages, "count", 1, 3000)
        compare(messages.signalArguments[0][0], "Transparency")
    }

    function test_cancel_delayed_mode_data() {
        return [
            {tag: "disabled", next: {osd: false}},
            {tag: "switch", next: {current: "max"}},
            {tag: "offline", next: {status: "offline"}},
            {tag: "restart", next: {revision: 1}},
            {tag: "reconnect", next: {sessionRevision: 12}},
            {tag: "press", next: {hdMicMuted: true}, text: "Microphone muted"},
            {tag: "conversation", next: {device: {settings: {mode: 3, conversation: 0}}},
                text: "Conversation Awareness off"}
        ]
    }

    function test_cancel_delayed_mode(data) {
        duringSpeech(4, 50, {revision: 10})
        duringSpeech(3, 38, {revision: 11})
        verify(osd.modeNotice.running)
        duringSpeech(3, 25, Object.assign({revision: 12}, data.next))
        verify(!osd.modeNotice.running)
        compare(osd.modeNotice.label, "")
        wait(10)
        compare(messages.count, data.text ? 1 : 0)
        if (data.text) compare(messages.signalArguments[0][0], data.text)
    }

    function test_volume_feedback() {
        report(3, {osd: false, name: "My AirPods", pairs: [{id: "buds", name: "My AirPods", connected: true}]})
        bridge.volumeFeedback(55, false)
        compare(volumeMessages.count, 1)
        compare(Array.from(volumeMessages.signalArguments[0]), [55, "My AirPods", "audio-headphones"])
        bridge.volumeFeedback(55, true)
        compare(volumeMessages.count, 2)
        compare(Array.from(volumeMessages.signalArguments[1]), [0, "My AirPods", "audio-volume-muted"])
        bridge.volumeFeedback(0, true)
        compare(volumeMessages.count, 3)
        compare(Array.from(volumeMessages.signalArguments[2]), [0, "My AirPods", "audio-volume-muted"])
        // Unmuted at 0% uses showText so Plasma does not label it "Muted".
        bridge.volumeFeedback(0, false)
        compare(volumeMessages.count, 3)
        compare(messages.count, 1)
        compare(Array.from(messages.signalArguments[0]), ["My AirPods · 0%", "audio-headphones"])
        // Without a pair name fall back to AirPods.
        report(3, {osd: false})
        bridge.volumeFeedback(40, false)
        compare(volumeMessages.count, 4)
        compare(Array.from(volumeMessages.signalArguments[3]), [40, "AirPods", "audio-headphones"])
        bridge.volumeFeedback(0, false)
        compare(messages.count, 2)
        compare(Array.from(messages.signalArguments[1]), ["AirPods · 0%", "audio-headphones"])
    }
}
