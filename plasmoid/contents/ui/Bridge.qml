import QtQuick
import "Translations.js" as Translations
import org.kde.plasma.workspace.dbus as DBus

QtObject {
    id: root
    readonly property string service: "io.github.Lucenx9.PlasmaPods"
    property bool storeWidget: false
    property var state: ({})
    readonly property bool ready: state.status === "ready"
    property int pickerSession: 0
    // Unlike pickerSession, this ignores pair switches and reconnects.
    property int serviceSession: 0
    property double revision: 0
    property string activeSession: ""
    signal revisionReset()
    onStateChanged: {
        const next = state.revision ?? 0
        const reset = next < revision
        // Wait can skip a whole connection between two identical offline lists.
        const pair = state.status === "ready" ? (state.current ?? "") + "\0" : ""
        const session = pair + (state.sessionRevision ?? "")
        if (!state.status || reset) {
            latestCommands.clear()
            lastError = ""
            serviceSession++
        }
        if (!state.status || reset || session !== activeSession) pickerSession++
        activeSession = session
        revision = next
        legacyVolume = null
        legacyMuted = null
        if (state.status && reset) revisionReset()
    }
    readonly property bool capturing: ready && ["starting","active"].includes(state.hdMic)
    readonly property bool micEnabled: ready && ["opening", "ready", "unmanaged", "starting", "active"].includes(state.hdMic)
    function stopMicrophone() {
        send(state.hdMicTrial ? "tryHD" : "hdMic", 0)
    }
    // Older services cannot mute and omit the state.
    readonly property bool micMuted: capturing && state.hdMicMuted === true
    readonly property string micSymbol: micMuted ? "microphone-sensitivity-muted" : "audio-input-microphone"
    readonly property string captureStatus: {
        if (!capturing) return ""
        if (state.hdMicStandby) return translate("Microphone still on between recordings")
        if (micMuted) return translate("Microphone muted")
        if (state.hdMicDictating) return translate("Dictation microphone in use")
        if (state.demo) return translate("Demo · Microphone simulated")
        return translate(state.hdMic === "starting" ? "Starting the microphone…" : "Microphone in use")
    }
    readonly property string micStatus: !micEnabled ? "" : captureStatus ||
        translate(state.hdMic === "opening" ? "Preparing the microphone…" : "Input ready")
    // A present Pending edit map wins even when empty.
    readonly property var sent: state.device?.pendingEdits === undefined ? state.device?.sent : undefined
    // Older services offer the refresh only for noise cancellation with one AirPod.
    readonly property bool canRefresh: ready && !!(state.canRefresh ?? state.canRefreshOne)
    readonly property string oneRefreshUnavailable: state.canRefreshOne === undefined
        ? translate("Reconnect your AirPods to check noise cancellation with one AirPod.")
        : Object.values(state.device?.pendingEdits ?? {}).some(edit => edit.state === "sent")
            ? translate("Waiting for AirPods…")
            : translate("AirPods haven’t confirmed noise cancellation with one AirPod.")
    readonly property string offModeWarning: ready && supports("allowOff")
        ? translate("Selecting Off turns off Hearing Protection where available.") : ""
    // Display hints only. Capabilities and profile capture require real reports.
    readonly property var defaults: ({
        press: 0, hold: 0, calls: 0, swipeInterval: 1, swipe: 1, crown: 0,
        cycle: 6, chime: 75, level: 50, one: 0, allowOff: 0, personal: 0, conversation: 0
    })
    readonly property var settings: {
        const values = {}
        for (const key of state.device?.model?.controls ?? []) {
            if (defaults[key] !== undefined)
                values[key] = state.savedControls?.[key] ?? defaults[key]
        }
        return Object.assign(values, state.device?.settings ?? {})
    }
    readonly property string systemLanguage: Qt.uiLanguage || Qt.locale().uiLanguages[0] || "en"
    readonly property bool italian: state.language === 2 ||
        (!state.language && /^it($|[-_])/i.test(systemLanguage))

    readonly property string current: state.current ?? ""
    // The connected and offline pages must show the same choice until Wait catches up.
    readonly property SettingRequest languageChoice: SettingRequest {
        api: root
        setting: "language"
        reported: root.state.language ?? 0
    }
    readonly property SettingRequest autoPause: SettingRequest {
        api: root
        setting: "pause"
    }
    // Both entry points wait for the service to report the default output.
    readonly property ChoiceDraft outputChoice: ChoiceDraft {
        api: root
        setting: "output"
        readonly property bool available: root.state.volume != null
        readonly property bool isDefault: available && root.state.default_output === true
        readonly property bool canSelect: available && !isDefault
        readonly property bool pending: canSelect && draft !== undefined
        session: available ? root.pickerSession : -1
        // A late rejection cannot describe a recovered or vanished output.
        onCanSelectChanged: if (!canSelect) root.discardCommand(setting)
        onAvailableChanged: if (!available) {
            root.discardCommand("volume")
            root.discardCommand("mute")
        }
    }
    readonly property ChoiceDraft volumeChoice: ChoiceDraft {
        api: root
        setting: "volume"
        session: outputChoice.session
        readonly property int value: root.queuedVolume ?? draft ?? root.state.volume ?? 0
        onLegacyAccepted: value => { root.legacyVolume = value }
        onSessionChanged: {
            root.wheelWrite++
            root.wheelInFlight = false
            root.queuedVolume = null
            root.legacyVolume = null
        }
    }
    readonly property ChoiceDraft muteChoice: ChoiceDraft {
        api: root
        setting: "mute"
        session: outputChoice.session
        readonly property bool value: draft ?? root.state.muted ?? false
        onLegacyAccepted: value => { root.legacyMuted = value === 1 }
        onSessionChanged: root.legacyMuted = null
    }
    readonly property HardwareChoice cycleChoice: HardwareChoice {
        api: root
        setting: "cycle"
        title: root.translate("Listening mode cycle") + (value === undefined ? " · —" : "")
    }
    readonly property int volumeStep: 5
    property int wheelWrite: 0
    property bool wheelInFlight: false
    property var queuedVolume: null
    property var legacyVolume: null
    property var legacyMuted: null
    readonly property int effectiveVolume: queuedVolume ?? volumeChoice.draft ?? legacyVolume ?? state.volume ?? 0
    readonly property bool effectiveMuted: muteChoice.draft !== undefined ? Boolean(muteChoice.draft) : (legacyMuted ?? state.muted ?? false)
    signal volumeFeedback(int volume, bool muted)
    function selectVolume(amount) {
        wheelWrite++
        wheelInFlight = false
        queuedVolume = null
        legacyVolume = null
        volumeChoice.select(amount)
    }
    function sendWheelVolume(target, preserveMuteError = false) {
        const id = ++wheelWrite
        wheelInFlight = true
        legacyVolume = null
        const priorError = preserveMuteError && failedCommand === "mute" ? lastError : ""
        const priorErrorId = errorId
        volumeChoice.select(target, accepted => {
            if (id !== wheelWrite) return
            const next = queuedVolume
            queuedVolume = null
            if (!accepted) {
                wheelInFlight = false
                legacyVolume = null
                volumeFeedback(effectiveVolume, effectiveMuted)
                return
            }
            if (next !== null && next !== target) {
                sendWheelVolume(next, true)
                return
            }
            wheelInFlight = false
        })
        if (priorError && !lastError) {
            lastError = priorError
            failedCommand = "mute"
            errorId = priorErrorId
        }
    }
    function stepVolume(steps) {
        if (!ready || !outputChoice.available || !steps) return
        const base = effectiveVolume
        const next = Math.max(0, Math.min(100, base + steps * volumeStep))
        const unmute = steps > 0 && effectiveMuted && state.muted != null
        if (next !== base) {
            if (wheelInFlight) queuedVolume = next
            else sendWheelVolume(next)
        }
        if (unmute) {
            const session = outputChoice.session
            muteChoice.select(0, accepted => {
                if (!accepted && outputChoice.session === session) {
                    legacyMuted = null
                    volumeFeedback(effectiveVolume, effectiveMuted)
                }
            })
        }
        volumeFeedback(next, unmute ? false : effectiveMuted)
    }
    function nextListeningMode() {
        if (!ready || !supports("mode") || modePending) return 0
        const currentMode = listeningMode
        if (!currentMode) return 0
        const order = [1, 3, 4, 2]
        const start = order.indexOf(currentMode)
        if (start < 0) return 0
        const available = state.modes ?? []
        const cycle = cycleChoice.value ?? defaults.cycle
        for (let offset = 1; offset < order.length; offset++) {
            const candidate = order[(start + offset) % order.length]
            if (((cycle >> (candidate - 1)) & 1) === 1 && available.includes(candidate))
                return candidate
        }
        return 0
    }
    readonly property string panelMiddleGuard: !ready || !state.device?.model ? ""
        : supports("mode") ? pickerSession + ":mode:" + nextListeningMode()
        : outputChoice.session + ":mute:" + (outputChoice.available && state.muted != null ? effectiveMuted : "")
    function panelMiddleClick() {
        if (!ready || !state.device?.model) return
        if (supports("mode")) {
            const next = nextListeningMode()
            if (next) modeChoice.select(next)
            return
        }
        if (!outputChoice.available || state.muted == null) return
        const nextMuted = !effectiveMuted
        const session = outputChoice.session
        muteChoice.select(Number(nextMuted), accepted => {
            if (!accepted && outputChoice.session === session) {
                legacyMuted = null
                volumeFeedback(effectiveVolume, effectiveMuted)
            }
        })
        volumeFeedback(effectiveVolume, nextMuted)
    }
    // The panel and tray share one choice, including the wait for SetFor and Wait.
    readonly property HardwareChoice modeChoice: HardwareChoice {
        api: root
        setting: "mode"
        title: root.translate("Noise Control")
    }
    // Some services publish Pending edits for other settings before supporting mode.
    readonly property var legacyMode: state.device?.pendingEdits?.mode === undefined ? state.pending : undefined
    readonly property var listeningMode: legacyMode || modeChoice.value
    readonly property bool modePending: !!legacyMode || modeChoice.inFlight.length > 0 || modeChoice.pending?.state === "sent"
    readonly property bool modeConfirmed: !!state.device?.settings?.mode && !modePending && !modeChoice.pending
    // The panel and the tray action can both change Conversation Awareness.
    readonly property HardwareChoice conversation: HardwareChoice {
        api: root
        setting: "conversation"
        title: root.translate("Conversation Awareness")
    }
    readonly property bool multiple: (state.pairs?.length ?? 0) > 1
    readonly property int panelLevel: {
        if (!ready || !state.indicator) return -1
        const levels = (state.device?.levels ?? []).slice(0, headphones ? 1 : 2)
            .filter(value => typeof value === "number" && value >= 0 && value <= 100)
        return levels.length ? Math.min(...levels) : -1
    }
    readonly property bool headphones: state.device?.headphones ?? false
    readonly property string design: headphones ? "max" : (state.device?.model?.design ?? "")
    readonly property url earpiece: {
        switch (design) {
        case "classic": return Qt.resolvedUrl("../images/classic.svg")
        case "third": return Qt.resolvedUrl("../images/third.svg")
        case "open": return Qt.resolvedUrl("../images/open.svg")
        case "pro3": return Qt.resolvedUrl("../images/pro3.svg")
        case "max": return Qt.resolvedUrl("../images/max.svg")
        default: return Qt.resolvedUrl("../images/bud.svg")
        }
    }
    readonly property url chargingCase: design === "classic" ? Qt.resolvedUrl("../images/case-tall.svg")
        : design === "open" ? Qt.resolvedUrl("../images/case-compact.svg") : Qt.resolvedUrl("../images/case.svg")
    readonly property int batteryCount: headphones ? 1 :
        (state.device?.model || state.device?.levels?.some(n => n != null)) ? 3 : 0
    readonly property var nearbyTooltip: {
        if (state.status !== "offline" && state.status !== "multiple") return null
        // With no selected pair, show one complete reading. The popup lists them all.
        let latest = null
        for (const [index, pair] of (state.pairs ?? []).entries()) {
            if (current && pair.id !== current) continue
            if (state.nearby_ids && !state.nearby_ids.includes(pair.id)) continue
            const sample = state.nearby?.[pair.id]
            if (sample?.seenAt > (latest?.sample.seenAt ?? 0))
                latest = {name: pairName(index), sample}
        }
        return latest
    }
    // Publish the current name and picker labels together, even across a pair switch.
    readonly property var pairNames: {
        const pairs = state.pairs ?? []
        const labels = []
        const counts = Object.create(null)
        for (let i = 0; i < pairs.length; ++i) {
            const name = pairs[i].name
            labels.push(name)
            counts[name] = (counts[name] ?? 0) + 1
        }
        const currentId = state.current ?? ""
        const index = pairs.findIndex(pair => pair.id === currentId)
        let reported = state.name ?? labels[index] ?? ""
        for (let i = 0; i < labels.length; ++i) {
            const name = labels[i]
            if (counts[name] === 1) continue
            // Keep literal aliases like "Buds (1)" distinct from picker numbers.
            let position = String(i + 1)
            while (counts[name + " (" + position + ")"])
                position = "#" + position
            const suffix = " (" + position + ")"
            labels[i] += suffix
            if (i === index) reported += suffix
        }
        // A report can match another pair's Bluetooth alias or numbered picker label.
        if (index >= 0 && reported !== labels[index] && labels.includes(reported))
            reported = labels[index]
        return {labels, current: reported}
    }
    function pairName(index) {
        return pairNames.labels[index] ?? ""
    }
    readonly property string currentPairName: pairNames.current
    readonly property string tooltipTitle: captureStatus || nearbyTooltip?.name ||
        (state.name ? currentPairName : "PlasmaPods")
    readonly property string batteryTooltip: {
        if (nearbyTooltip) {
            const sample = nearbyTooltip.sample
            return nearbyTime(sample) + "\n" + batteryLines(sample, false)
        }
        if (!state.device || !ready || !batteryCount) return translate("Open PlasmaPods")
        return batteryLines(state.device, headphones)
    }
    function nearbyTime(sample) {
        return translate("Last BLE reading") + " · " + Qt.formatDateTime(new Date(sample.seenAt), "HH:mm:ss")
    }
    function batteryLines(device, single) {
        const parts = single ? [translate("Headphones")] :
            [translate("Left"), translate("Right"), translate("Case")]
        return parts.map((name, slot) => {
            const level = device.levels?.[slot]
            if (level == null) return name + " —"
            const status = device.optimized?.[slot] ? translate("Optimized") :
                device.charging?.[slot] ? translate("Charging") : ""
            return name + " " + level + "%" + (status ? " · " + status : "")
        }).join("\n")
    }
    function supports(key) {
        return state.device?.model?.controls?.includes(key) ?? false
    }
    function translate(source) {
        return italian ? (Translations.italian[source] ?? source) : source
    }
    function errorMessage(source) {
        if (!source) return ""
        return translate(Object.prototype.hasOwnProperty.call(Translations.italian, source) ?
                         source : "Command failed. Try again.")
    }
    function isDefault(key) {
        return defaults[key] !== undefined && supports(key) && state.savedControls?.[key] === undefined &&
            state.device?.settings?.[key] === undefined && (state.device?.pendingEdits ?? sent)?.[key] === undefined
    }
    function fallbackLabel(key, title) {
        if (state.device?.settings?.[key] !== undefined || settings[key] === undefined) return title
        if (state.savedControls?.[key] !== undefined) return title + " · " + translate("saved")
        // Apple documents the cycle for earbuds and Max 1, not for Max with Adaptive Audio.
        const documented = key === "calls" || key === "cycle" && !(headphones && supports("level"))
        return title + " · " + translate(documented ? "default" : "widget default")
    }
    property string lastError: ""
    property string failedCommand: ""
    readonly property string failure: errorMessage(lastError)
    property int commandId: 0
    readonly property var latestCommands: new Map()
    property int errorId: 0
    function globalPreference(key) {
        return ["language", "indicator", "setup"].includes(key)
    }
    function discardCommand(command) {
        latestCommands.delete(command)
        if (failedCommand === command) {
            lastError = ""
            errorId = 0
        }
    }
    function resetCommands() {
        commandId++
        // A pair switch cannot settle an app preference or dismiss its failure.
        for (const command of Array.from(latestCommands.keys())) {
            if (!globalPreference(command)) latestCommands.delete(command)
        }
        if (!globalPreference(failedCommand)) {
            lastError = ""
            // A dismissed pair error cannot outrank an app preference still in flight.
            errorId = 0
        }
    }
    onPickerSessionChanged: resetCommands()
    onCurrentChanged: resetCommands()
    property string previous: ""
    // A restart between Wait calls can reset the revision without a failed reply.
    readonly property DBus.DBusServiceWatcher serviceWatcher: DBus.DBusServiceWatcher {
        property int generation: 0
        watchedService: root.service
        onRegisteredChanged: if (registered) {
            root.retryNow()
        } else {
            generation++
            root.previous = ""
            root.state = {}
        }
    }
    readonly property var pending: new Set()
    property Timer retry: Timer {
        interval: 2500
        onTriggered: root.watch()
    }
    function request(method, args, iface = service) {
        return DBus.SessionBus.asyncCall({
            service: service, path: "/PlasmaPods", iface: iface,
            member: method, arguments: args
        })
    }
    function call(method, args, callback, iface = service) {
        const reply = request(method, args, iface)
        function cancel() {
            if (reply) reply.finished.disconnect(finish)
        }
        function finish() {
            pending.delete(cancel)
            cancel()
            callback(reply)
        }
        pending.add(cancel)
        reply.finished.connect(finish)
        if (reply.isFinished) finish()
        return reply
    }
    function send(key, value, finished) {
        const id = ++commandId
        const perSlot = ["profileSave", "profileDelete", "profileDetect", "profileRule"].includes(key)
        const perPair = ["forget", "forgetPair", "retryKeys"].includes(key)
        const command = perSlot ? key + "." + String(value).split(":")[0] : perPair ? key + "." + value : key
        latestCommands.set(command, id)
        lastError = ""
        const remember = current && state.savedControls && supports(key) && key !== "microphone"
        const args = [remember ? "remember." + key : key, String(value)]
        if (current) args.unshift(current)
        call(current ? "SetFor" : "Set", args, reply => {
            if (finished) {
                // Older services returned "ok" without a revision.
                const revision = reply.isError ? 0 : Number(String(reply.value ?? "")) || 0
                finished(!reply.isError, revision, reply.isError ? reply.error.message : "")
            }
            // Only a retry of the same command supersedes its unanswered request.
            if (latestCommands.get(command) !== id) return
            latestCommands.delete(command)
            if (reply.isError && id > errorId) {
                errorId = id
                failedCommand = command
                lastError = reply.error.message
            }
        })
    }
    // Wait with no previous payload samples the state immediately. Never feed
    // this reply into the long poll, which may have advanced in the meantime.
    function readRevision(finished) {
        const session = pickerSession
        call("Wait", [""], reply => {
            if (reply.isError || pickerSession !== session) return
            let snapshot
            try {
                snapshot = JSON.parse(String(reply.value))
            } catch (error) {
                return
            }
            if (snapshot?.current !== current || snapshot.sessionRevision !== state.sessionRevision) return
            if (Number.isSafeInteger(snapshot.revision) && snapshot.revision > 0) finished(snapshot.revision)
        })
    }
    function resetWatch() {
        // A failed retry while setup is open is still the same absence.
        if (state.status) state = {}
        previous = ""
        retry.restart()
    }
    function retryNow() {
        // Otherwise startup or the previous Wait already handles the next poll.
        if (!retry?.running) return
        retry.stop()
        watch()
    }
    function watch() {
        const generation = serviceWatcher.generation
        call("Wait", [previous], reply => {
            if (generation !== serviceWatcher.generation) return Qt.callLater(root.watch)
            // Plasma wraps strings in DBus.string, even on an unchanged idle reply.
            const payload = reply.isError ? "" : String(reply.value ?? "")
            if (!payload) return resetWatch()
            if (previous !== payload) {
                let next
                try {
                    next = JSON.parse(payload)
                } catch (error) {
                    return resetWatch()
                }
                if (typeof next?.status !== "string") return resetWatch()
                // Only one long poll is in flight. A lower revision starts a new service
                // sequence. Reusing the old payload would make every Wait return immediately.
                previous = payload
                state = next
            }
            Qt.callLater(root.watch)
        })
    }
    Component.onCompleted: watch()
    Component.onDestruction: {
        pending.forEach(cancel => cancel())
        pending.clear()
    }
}
