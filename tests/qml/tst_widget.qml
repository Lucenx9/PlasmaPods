import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "PlasmaPods"
    when: windowShown
    width: 402
    height: 562
    visible: true

    Pods.Bridge { id: bridge }
    Pods.Panel { id: panel; api: bridge; anchors.fill: parent }

    Pods.QuickAction { id: adaptive; api: bridge; mode: 4; title: "Adaptive" }
    Pods.QuickAction { id: conversation; api: bridge; mode: 0; title: "Conversation Awareness" }

    function test_proximity_choices() {
        panel.preferences = true
        try {
            mouseClick(findChild(panel, "openNearby"))
            const enable = findChild(panel, "proximity")
            const automatic = findChild(panel, "autoConnect")
            tryVerify(() => enable.visible && !automatic.enabled)
            enable.change(true)
            tryVerify(() => automatic.enabled)
            automatic.change(true)
            tryVerify(() => bridge.state.autoConnect === true && automatic.enabledValue)
            enable.change(false)
            tryVerify(() => !bridge.state.proximity && !bridge.state.autoConnect && !automatic.enabled && !automatic.enabledValue)
        } finally {
            panel.preferences = false
        }
    }
    function test_microphone() {
        panel.preferences = true
        try {
            mouseClick(findChild(panel, "openAudio"))
            tryVerify(() => findChild(panel, "micPicker").width > 0)
            waitForRendering(panel, 250)
            const control = findChild(panel, "microphone")
            const picker = findChild(control, "micPicker")
            const menu = findChild(control, "micOptions")
            verify(picker && picker.visible)
            picker.forceActiveFocus(Qt.TabFocusReason)
            keyClick(Qt.Key_Space)
            tryVerify(() => menu.opened)
            compare(menu.itemAt(2).objectName, "micSide2")
            keyClick(Qt.Key_Down)
            tryVerify(() => menu.currentIndex >= 0)
            for (let i = 0; i < 3 && menu.currentIndex !== 2; i++) keyClick(Qt.Key_Down)
            compare(menu.currentIndex, 2)
            keyClick(Qt.Key_Space)
            tryVerify(() => !menu.visible)
            tryVerify(() => bridge.settings.microphone === 2)
            mouseClick(picker)
            tryVerify(() => menu.opened)
            compare(menu.itemAt(0).checked, false)
            compare(menu.itemAt(2).checked, true)
            keyClick(Qt.Key_Escape)
            tryVerify(() => !menu.visible && picker.activeFocus)
            compare(menu.count, 3)
            keyClick(Qt.Key_Tab)
            const quality = findChild(control, "hdMic")
            const viewport = panel.contentItem.parent
            tryVerify(() => quality.visualFocus)
            compare(quality.title, bridge.translate("Turn off HD"))
            compare(bridge.state.hdMic, "ready")
            verify(!bridge.capturing && bridge.state.hdMicDefault && bridge.state.hdMicKeepOn)
            keyClick(Qt.Key_Space)
            tryVerify(() => !bridge.micEnabled && !bridge.state.rememberedHD)
            compare(quality.title, italian ? "Configura…" : "Set up…")
            compare(quality.Accessible.description, italian ? "Sperimentale" : "Experimental")
            verify(quality.width >= quality.implicitWidth)
            keyClick(Qt.Key_Space)
            const enable = findChild(control, "enableHD")
            tryVerify(() => enable.visible && !menu.visible)
            verify(!bridge.micEnabled)
            const advanced = findChild(control, "advancedHD")
            advanced.forceActiveFocus(Qt.TabFocusReason)
            keyClick(Qt.Key_Space)
            tryVerify(() => findChild(control, "hdMicDictation").visible)
            enable.forceActiveFocus(Qt.TabFocusReason)
            keyClick(Qt.Key_Space)
            tryVerify(() => bridge.state.hdMic === "active")
            tryVerify(() => quality.visualFocus)
            waitForRendering(panel, 250)
            tryVerify(() => panel.contentY <= Math.max(0, panel.contentHeight - panel.height)
                && quality.mapToItem(viewport, 0, 0).y >= 0, 500, "Return to the HD action after keyboard activation")
            verify(bridge.state.hdMicKeepOn)
            compare(bridge.state.rememberedHD, "stereo")
            tryVerify(() => !menu.visible)
            verify(findChild(panel, "settingsStopMic").visible)
            waitForRendering(panel, 250)
            compare(bridge.settings.microphone, 2)
            compare(quality.title, bridge.translate("Turn off HD"))
            mouseClick(picker)
            tryVerify(() => menu.opened)
            // Max 1 has only the explicit microphone trial.
            bridge.send("select", "demo-1")
            tryVerify(() => bridge.headphones)
            compare(bridge.state.hdMic, null)
            tryVerify(() => !menu.visible)
            mouseClick(findChild(panel, "openAudio"))
            waitForRendering(panel, 250)
            tryVerify(() => !picker.visible && quality.visible && quality.enabled)
            verify(bridge.state.hdMicTrial && !bridge.state.hdMicTrial.aac)
            bridge.send("select", "demo-2")
            tryVerify(() => bridge.headphones && bridge.state.hdMic === "ready")
            mouseClick(findChild(panel, "openAudio"))
            tryVerify(() => !picker.visible && quality.visible)
            waitForRendering(panel, 250)
            const standby = findChild(control, "hdMicKeepOn")
            verify(standby.visible && standby.checked)
            standby.Accessible.toggleAction()
            tryVerify(() => !bridge.state.hdMicKeepOn)
            mouseClick(quality)
            tryVerify(() => bridge.state.hdMic === "off")
            compare(quality.title, bridge.translate("Set up…"))
            mouseClick(quality)
            tryVerify(() => enable.visible && !menu.visible)
            verify(!findChild(control, "standbyHD").visible)
            waitForRendering(panel, 250)
            mouseClick(advanced)
            tryVerify(() => findChild(control, "hdMicDictation").visible)
            waitForRendering(panel, 250)
            tryVerify(() => enable.mapToItem(panel, 0, enable.height).y <= panel.height, 500, "Keep confirmation in view")
            mouseClick(enable)
            tryVerify(() => bridge.capturing)
            waitForRendering(panel, 250)
            tryVerify(() => panel.contentY <= Math.max(0, panel.contentHeight - panel.height)
                && quality.mapToItem(viewport, 0, 0).y >= 0, 500, "Return to the HD action after pointer activation")
            verify(!bridge.state.hdMicKeepOn)
            tryVerify(() => !menu.visible)
            mouseClick(findChild(panel, "settingsStopMic"))
            tryVerify(() => !bridge.capturing)
            compare(quality.title, bridge.translate("Set up…"))
            bridge.send("select", "demo-0")
            tryVerify(() => !bridge.headphones)
            verify(bridge.micEnabled)
            tryCompare(picker, "text", bridge.translate("Left"))
            verify(bridge.state.hdMicKeepOn)
            compare(bridge.state.microphoneSide, 2)
            mouseClick(findChild(panel, "openAudio"))
            tryVerify(() => picker.visible)
            waitForRendering(panel, 250)
            mouseClick(picker)
            tryCompare(menu, "opened", true)
            verify(waitForPolish(menu.contentItem))
            mouseClick(menu.itemAt(0))
            tryVerify(() => bridge.state.microphoneSide === 0)
            compare(picker.text, bridge.translate("Automatic"))
            bridge.send("select", "demo-2")
            tryVerify(() => bridge.headphones && bridge.state.hdMic === "off")
            verify(!bridge.state.hdMicKeepOn && !bridge.state.rememberedHD)
        } finally {
            panel.preferences = false
            bridge.send("select", "demo-0")
            tryVerify(() => !bridge.headphones)
            bridge.send("hdMic", 0)
            tryVerify(() => bridge.state.hdMic === "off")
            bridge.send("hdMicKeepOn", 0)
            tryVerify(() => !bridge.state.hdMicKeepOn)
        }
    }
    function test_switch_pairs() {
        const picker = findChild(panel, "pairPicker")
        verify(picker.visible)
        compare(picker.currentIndex, 0)
        verify(conversation.visible && adaptive.visible)
        picker.activated(1)
        tryVerify(() => bridge.headphones)
        tryCompare(picker, "currentIndex", 1)
        tryCompare(picker, "switching", false)
        verify(!adaptive.visible && !conversation.visible)
        panel.preferences = true
        verify(!findChild(panel, "openNearby").visible)
        panel.preferences = false
        picker.activated(0)
        tryVerify(() => !bridge.headphones && adaptive.visible)
        tryCompare(picker, "currentIndex", 0)
    }
    function test_quick_actions() {
        bridge.send("mode", 3)
        tryVerify(() => bridge.settings.mode === 3)
        verify(!adaptive.checked && adaptive.enabled)
        adaptive.trigger()
        tryVerify(() => bridge.settings.mode === 4 && adaptive.checked)
        const wasChecked = conversation.checked
        conversation.trigger()
        tryVerify(() => bridge.settings.conversation === (wasChecked ? 0 : 1))
        compare(conversation.checked, !wasChecked)
        const original = bridge.state
        try {
            const device = Object.assign({}, original.device, {pendingEdits: {mode: {value: 2, state: "sent"}}})
            bridge.state = Object.assign({}, original, {device})
            verify(!adaptive.enabled)
        } finally {
            bridge.state = original
        }
    }
    function test_same_names() {
        const picker = findChild(panel, "pairPicker")
        const original = bridge.state
        try {
            bridge.state = Object.assign({}, original, {
                pairs: original.pairs.map(pair => Object.assign({}, pair, {name:"AirPods"}))
            })
            tryCompare(picker, "displayText", "AirPods (1)")
            picker.popup.open()
            tryCompare(picker.popup, "opened", true)
            // The KDE desktop style wraps the list in a ScrollView.
            const content = picker.popup.contentItem
            const list = content instanceof ListView ? content : content.contentItem
            tryVerify(() => list.itemAtIndex(1)?.contentItem.text === "AirPods (2)")
            compare(list.itemAtIndex(0).Accessible.name, "AirPods (1)")
            compare(list.itemAtIndex(0).Accessible.description, bridge.translate("Connected"))
            compare(list.itemAtIndex(1).Accessible.name, "AirPods (2)")
            compare(list.itemAtIndex(1).Accessible.description, "")
        } finally {
            picker.popup.close()
            bridge.state = original
            tryCompare(picker.popup, "visible", false)
        }
    }

    property var initial
    function initTestCase() {
        tryCompare(bridge, "ready", true)
        verify(bridge.state.demo === true, "This test requires the demo service")
        initial = bridge.state
    }
    function init() {
        tryCompare(bridge, "ready", true)
    }
    function cleanupTestCase() {
        if (!initial || !bridge.state.demo || bridge.current !== initial.current) return
        // Other test cases share this demo and exercise the original controls.
        if (bridge.settings.level !== initial.device.settings.level)
            bridge.send("level", initial.device.settings.level)
        if (bridge.state.duck !== initial.duck) bridge.send("duck", initial.duck)
        if (bridge.state.pause !== initial.pause) bridge.send("pause", Number(initial.pause))
        tryVerify(() => bridge.settings.level === initial.device.settings.level &&
            bridge.state.duck === initial.duck && bridge.state.pause === initial.pause)
    }
    readonly property bool italian: Qt.locale().name.startsWith("it")
    function test_listening_profiles() {
        panel.preferences = true
        waitForRendering(panel, 250)
        try {
            mouseClick(findChild(panel, "openProfiles"))
            const save = findChild(panel, "saveProfile")
            tryVerify(() => save.visible && save.enabled)
            mouseClick(save)
            tryVerify(() => !!bridge.state.profiles[0].settings)
            verify(waitForPolish(panel.Window.window))
            mouseClick(findChild(panel, "detectApp"))
            tryVerify(() => bridge.state.profiles[0].app === "org.example.Music")
            const rule = findChild(panel,"appRule")
            rule.text = "org.example.Audio"
            mouseClick(findChild(panel, "saveRule"))
            tryVerify(() => bridge.state.profiles[0].app === "org.example.Audio")
            const app = "org.example.".padEnd(127, "a") + "Z"
            rule.text = " ".repeat(9) + app
            mouseClick(findChild(panel, "saveRule"))
            tryVerify(() => bridge.state.profiles[0].app !== "org.example.Audio")
            compare(bridge.state.profiles[0].app, app)
            mouseClick(findChild(panel, "deleteProfile"))
            tryVerify(() => !bridge.state.profiles[0].settings && !bridge.state.profiles[0].app)
        } finally { panel.preferences = false }
    }
    function test_device_details() {
        panel.preferences = true
        mouseClick(findChild(panel,"openDiagnostics"))
        const details = findChild(panel, "details")
        try {
            verify(details.visible)
            waitForRendering(details, 250)
            verify(!bridge.previous.includes("DEMO123"))
            mouseClick(findChild(panel, "serialToggle"))
            tryVerify(() => details.serials[0] === "DEMO123")
            const versions = findChild(details, "versions")
            verify(waitForPolish(versions.Window.window))
            const values = versions.children.filter(cell => cell.objectName === "value")
            compare(values[values.length - 1].text, "DEMO123")
            verify(values[0].x > 0)
            compare(new Set(values.map(cell => cell.x)).size, 1)
            const editor = findChild(panel, "nameEditor")
            editor.text = "Caffè"
            mouseClick(findChild(panel, "rename"))
            tryCompare(panel, "title", "Caffè")
        } finally {
            panel.preferences = false
            compare(details.serials.length, 0)
        }
    }
    function test_status_and_settings_navigation() {
        const original = bridge.state
        try {
            bridge.state = Object.assign({}, original, {device:Object.assign({}, original.device, {positions:["inEar","inCase"]})})
            verify(panel.sub.includes(italian ? "custodia" : "case"))
            verify(!panel.sub.includes(italian ? "Sinistro" : "Left"))
            panel.preferences = true
            mouseClick(findChild(panel,"openDiagnostics"))
            const positions = findChild(panel, "earPositions")
            verify(positions.text.includes(italian ? "Secondario · nella custodia" : "Secondary · in case"))
            for (const [status, label] of [["outOfEar", italian ? "non indossato" : "out of ear"],
                                          ["disconnected", italian ? "disconnesso" : "disconnected"]]) {
                bridge.state = Object.assign({}, original, {device:Object.assign({}, original.device, {positions:["inEar",status]})})
                verify(positions.text.endsWith(label))
            }
            bridge.state = original
            mouseClick(findChild(panel,"preferences"))
            const entry = findChild(panel, "openDesktop")
            verify(entry.visible)
            mouseClick(entry)
            tryVerify(() => findChild(panel, "alerts").visible)
            findChild(panel,"alerts").change(true)
            tryVerify(() => bridge.state.alerts)
            mouseClick(findChild(panel, "preferences"))
            tryVerify(() => entry.visible)
            verify(panel.preferences)
            mouseClick(findChild(panel,"openAudio"))
            tryVerify(() => findChild(panel,"output").visible)
            waitForRendering(panel, 250)
            mouseClick(findChild(panel,"output"))
            tryVerify(() => bridge.state.default_output)
        } finally {
            panel.preferences = false
        }
    }
    function test_media_settings() {
        bridge.send("pause", 1)
        tryVerify(() => bridge.state.pause)
        bridge.send("resume", 0)
        tryVerify(() => bridge.state.resume === false)
        panel.preferences = true
        try {
            mouseClick(findChild(panel, "openAudio"))
            const resume = findChild(panel, "resume")
            verify(resume.visible && !resume.checked)
            resume.change(true)
            tryVerify(() => bridge.state.resume)
            findChild(panel, "stem").change(true)
            tryVerify(() => bridge.state.device.stem)
            findChild(panel, "duck").activated(2)
            tryVerify(() => bridge.state.duck === 25)
            bridge.send("pause", 0)
            tryVerify(() => !bridge.state.resume && !resume.visible)
        } finally {
            panel.preferences = false
        }
    }
    function test_indicator_excludes_case() {
        const original = bridge.state
        try {
            for (const [levels,headphones,expected] of [
                [[90,32,1],false,32], [[null,75,60],false,75], [[0,50,5],false,0],
                [[null,null,60],false,-1], [[91,null,null],true,91]
            ]) {
                bridge.state = {status:"ready", indicator:true, device:{levels,headphones,charging:[false,false,false]}}
                compare(bridge.panelLevel, expected)
            }
        } finally { bridge.state = original }
    }

    function test_language() {
        const pause = findChild(panel, "pause")
        compare(pause.text, italian ? "Pausa automatica" : "Auto Pause")
        mouseClick(findChild(panel, "preferences"))
        const picker = findChild(panel, "languagePicker")
        verify(picker.visible)
        picker.activated(2)
        tryCompare(pause,"text","Pausa automatica")
        tryVerify(() => bridge.state.language === 2)
        compare(picker.currentIndex, 2)
        compare(findChild(panel, "mode4").text, "Adattiva")
        bridge.send("mode",99)
        tryCompare(bridge, "failure", "Comando non disponibile")
        picker.activated(1)
        tryCompare(pause,"text","Auto Pause")
        compare(findChild(panel, "mode4").text,"Adaptive")
        bridge.send("mode",99)
        tryCompare(bridge, "failure", "Command unavailable")
        picker.activated(0)
        tryVerify(() => bridge.state.language === 0)
        compare(pause.text, italian ? "Pausa automatica" : "Auto Pause")
        mouseClick(findChild(panel, "preferences"))
    }
    function test_long_offline_alias_keeps_controls_visible() {
        const original = bridge.state
        const title = "AirPods Pro ".repeat(12)
        try {
            bridge.state = {status:"offline",name:title,demo:true}
            tryCompare(panel,"ready",false)
            waitForRendering(panel, 250)
            const label = findChild(panel, "offlineTitle")
            const button = findChild(panel, "reconnect")
            verify(button.visible)
            const position = button.mapToItem(panel,0,0)
            verify(position.x >= 0 && position.x + button.width <= panel.width,
                   "Connect spans " + position.x + " to " + (position.x + button.width))
            verify(label.visible)
            const origin = label.mapToItem(panel,0,0)
            verify(origin.x >= 0 && origin.x + label.width <= panel.width,
                   "Label spans " + origin.x + " to " + (origin.x + label.width))
        } finally {
            bridge.state = original
        }
    }
    function test_model_controls_and_headset_battery() {
        const original = bridge.state
        function profile(controls, headphones) {
            bridge.state = {status:"ready", demo:true, modes:[1,2,3], device:{
                model:{name:headphones ? "AirPods Max 1" : "AirPods 4", controls:controls},
                headphones:headphones, levels:[81,null,null], charging:[false,false,false]}}
        }
        try {
            bridge.state = {status:"ready", demo:true, device:{levels:[null,null,null], charging:[false,false,false]}}
            tryVerify(() => !findChild(panel, "gauge0"))
            profile(["microphone","hold"],false)
            verify(!findChild(panel, "mode2").visible)
            verify(!findChild(panel, "conversation").visible)
            profile(["mode"],true)
            tryVerify(() => findChild(panel, "mode2").visible)
            verify(!findChild(panel, "mode4").visible)
            verify(!findChild(panel, "conversation").visible)
            compare(findChild(panel, "gauge0").title, italian ? "Cuffie" : "Headphones")
            compare(findChild(panel, "gauge0").level,81)
            tryVerify(() => !findChild(panel, "gauge1"))
            mouseClick(findChild(panel, "preferences"))
            mouseClick(findChild(panel, "openAudio"))
            tryVerify(() => findChild(panel, "output").visible)
            verify(!findChild(panel, "microphone").visible)
            verify(!findChild(panel, "one").visible)
        } finally {
            panel.preferences = false
            bridge.state = original
        }
    }
    function test_popup_follows_visible_controls() {
        const original = bridge.state
        const base = { status:"ready", name:"AirPods Pro 2", modes:[1,2,3], volume:55 }
        function show(design, controls, headphones) {
            bridge.state = Object.assign({}, base, {device:{
                model:{design, controls}, headphones, levels:[70,65,56], charging:[false,false,false]
            }})
            waitForRendering(panel, 250)
        }
        try {
            show("classic", [], false)
            compare(panel.implicitHeight, Math.ceil(panel.contentHeight))
            const basic = panel.implicitHeight
            verify(basic < 390)
            // This test window also simulates a taller, fixed-size tray.
            tryVerify(() => findChild(panel, "art0").height > 48)
            const icon = findChild(panel, "preferences")
            const headerY = icon.mapToItem(panel, 0, 0).y
            verify(headerY < 40)
            bridge.state = Object.assign({}, base, {device: {}})
            verify(waitForPolish(panel.Window.window))
            compare(icon.mapToItem(panel, 0, 0).y, headerY)
            const pause = findChild(panel, "pause")
            verify(pause.mapToItem(panel, 0, pause.height).y <= panel.implicitHeight)
            show("max", ["mode"], true)
            compare(panel.implicitHeight, Math.ceil(panel.contentHeight))
            verify(panel.implicitHeight > basic && panel.implicitHeight < 500)
            panel.preferences = true
            waitForRendering(panel, 250)
            verify(panel.implicitHeight <= 562)
            bridge.state = original
            waitForRendering(panel, 250)
            verify(panel.implicitHeight <= 562)
            compare(panel.implicitHeight, Math.min(562, Math.ceil(panel.contentHeight)))
            panel.preferences = false
            show("classic", [], false)
            compare(panel.implicitHeight, basic)
            compare(panel.contentY, 0)
        } finally {
            panel.preferences = false
            bridge.state = original
        }
    }

    function test_rendered_battery_rings() {
        const original = bridge.state
        const levels = [25, 50, 75]
        const device = Object.assign({}, original.device, {levels})
        let english
        try {
            for (const language of [1, 2]) {
                bridge.state = Object.assign({}, original, {language, device})
                const titles = language === 1 ? ["Left", "Right", "Case"] : ["Sinistro", "Destro", "Custodia"]
                waitForRendering(panel, 250)
                const image = grabImage(panel)
                if (language === 1) english = image
                for (let i = 0; i < levels.length; i++) {
                    const gauge = findChild(panel, "gauge" + i)
                    const art = findChild(panel, "art" + i)
                    tryCompare(art, "status", Image.Ready)
                    compare(gauge.title, titles[i])
                    if (language === 2) {
                        const bottom = gauge.mapToItem(panel, 0, gauge.height)
                        let changed = 0
                        for (let y = bottom.y - 14; y < bottom.y; y++)
                            for (let x = bottom.x; x < bottom.x + gauge.width; x++)
                                if (!Qt.colorEqual(image.pixel(x, y), english.pixel(x, y))) changed++
                        verify(changed > 20, titles[i] + " label did not repaint")
                    }

                    // Sample the painted arc away from its rounded ends and the SVG.
                    const center = art.mapToItem(panel, art.width / 2, art.height / 2)
                    const radius = Math.min(art.parent.width, art.parent.height) / 2 - 3
                    verify(radius >= 32)
                    for (let step = 0; step < 12; step++) {
                        const angle = (step + 0.5) * Math.PI / 6
                        const x = Math.floor(center.x + radius * Math.sin(angle))
                        const y = Math.floor(center.y - radius * Math.cos(angle))
                        compare(Qt.colorEqual(image.pixel(x, y), gauge.ink), step < 3 * (i + 1),
                                titles[i] + " ring at step " + step + ", got " + image.pixel(x, y))
                    }
                }
            }
        } finally { bridge.state = original }
    }

    function test_profile_art_data() {
        return [
            {tag:"long stem", design:"classic", bud:"classic", podCase:"case-tall"},
            {tag:"third", design:"third", bud:"third", podCase:"case"},
            {tag:"open", design:"open", bud:"open", podCase:"case-compact"},
            {tag:"pro", design:"pro", bud:"bud", podCase:"case"},
            {tag:"pro 3", design:"pro3", bud:"pro3", podCase:"case"},
            {tag:"max", design:"max", bud:"max"}
        ]
    }
    function test_profile_art(data) {
        const original = bridge.state
        try {
            bridge.state = {status:"ready", name:"AirPods Pro 2", device:{
                model:{design:data.design,controls:[]}, headphones:data.design === "max",
                levels:[84,67,90],charging:[false,false,false]}}
            function checkImage(id, file) {
                const picture = findChild(panel, id)
                verify(!!picture, id)
                tryCompare(picture, "status", Image.Ready)
                verify(picture.source.toString().endsWith("/"+file+".svg"), picture.source.toString())
            }
            checkImage("art0", data.bud)
            if (data.podCase) {
                checkImage("art2", data.podCase)
                verify(findChild(panel, "art1").mirror)
            }
            panel.preferences = true
            checkImage("settingsArt0", data.bud)
        } finally {
            panel.preferences = false
            bridge.state = original
        }
    }

    function test_pinned_settings_preserve_individual_choices() {
        const original = bridge.settings.personal
        const preferred = 1 - original
        try {
            bridge.send("personal", preferred)
            tryVerify(() => bridge.settings.personal === preferred)
            bridge.send("restore", 1)
            tryVerify(() => bridge.state.restore)
            bridge.send("personal", original)
            tryVerify(() => bridge.settings.personal === original)
            bridge.send("restore", 0)
            tryVerify(() => !bridge.state.restore)
            bridge.send("disconnect", 1)
            tryVerify(() => !bridge.ready)
            bridge.send("connect", 1)
            tryVerify(() => bridge.ready)
            compare(bridge.state.device.settings.personal, preferred)
        } finally {
            bridge.send("personal", original)
            tryVerify(() => bridge.settings.personal === original)
        }
    }
    function test_widget_choices_per_pair() {
        const choices = {press:2, hold:1, calls:1, chime:0, swipe:0, swipeInterval:3,
                         one:1, allowOff:0, cycle:14, personal:1, conversation:0, level:21, mode:3}
        const initial = bridge.settings
        const stem = findChild(panel, "stem")
        const forwarding = bridge.state.device.stem
        function apply(values) {
            for (const key in choices) {
                bridge.send(key, values[key])
                tryVerify(() => bridge.state.device.settings[key] === values[key])
            }
        }
        try {
            apply(choices)
            stem.change(true)
            tryVerify(() => bridge.state.device.stem)
            bridge.send("select", "demo-1")
            tryVerify(() => bridge.headphones)
            compare(bridge.settings.press, 0)
            compare(bridge.settings.chime, 75)
            verify(!bridge.state.device.stem)
            bridge.send("crown", 1)
            tryVerify(() => bridge.settings.crown === 1)
            bridge.send("select", "demo-0")
            tryVerify(() => !bridge.headphones)
            for (const key in choices)
                compare(bridge.state.device.settings[key], choices[key], key)
            verify(bridge.state.device.stem)
            bridge.send("select", "demo-1")
            tryVerify(() => bridge.headphones)
            compare(bridge.settings.crown, 1)
            bridge.send("crown", 0)
            tryVerify(() => bridge.settings.crown === 0)
        } finally {
            bridge.send("select", "demo-0")
            tryVerify(() => !bridge.headphones)
            apply(initial)
            stem.change(forwarding)
            tryVerify(() => bridge.state.device.stem === forwarding)
        }
    }
    function test_unknown_values() {
        const original = bridge.state
        try {
            bridge.state = {status:"ready", demo:true, modes:[3,4], device:{model:original.device.model,settings:{mode:4},levels:[],charging:[]}}
            verify(findChild(panel, "mode4").visible)
            verify(findChild(panel, "conversation").visible)
            const toggle = findChild(panel, "conversation")
            verify(toggle.known && !toggle.enabledValue)
            verify(toggle.text.endsWith(bridge.translate("widget default")))
            toggle.clicked()
            const options = findChild(toggle, "toggleOptions")
            tryCompare(options, "opened", true)
            options.close()
            compare(findChild(panel, "adaptiveLevel").visible, true)
            compare(findChild(panel, "noiseAllowed").value, 50)
            for (const key of ["personal", "allowOff", "one"]) {
                const control = findChild(panel, key)
                verify(control.known && !control.enabledValue)
                verify(control.text.endsWith(bridge.translate("widget default")))
            }
            verify(!findChild(panel, "mode1").enabled)
            bridge.state = Object.assign({}, bridge.state, {savedControls:{one:1, personal:0, conversation:1}})
            verify(toggle.enabledValue && toggle.text.endsWith(bridge.translate("saved")))
            verify(findChild(panel, "one").enabledValue)
            verify(!findChild(panel, "mode2").enabled)
            bridge.state = Object.assign({}, bridge.state, {device:Object.assign({}, bridge.state.device,
                {settings:{mode:4, conversation:0}})})
            verify(!toggle.enabledValue && !toggle.text.endsWith(bridge.translate("saved")))
            const pendingEdits = {conversation: {value: 1, state: "sent"}}
            bridge.state = Object.assign({}, bridge.state, {revision: original.revision + 1,
                device: Object.assign({}, bridge.state.device, {pendingEdits})})
            verify(toggle.enabledValue)
            compare(toggle.text, bridge.translate("Conversation Awareness"))
        } finally {
            bridge.state = original
        }
    }
    function test_adaptive_noise_direction() {
        verify(waitForPolish(panel.Window.window))
        const slider = findChild(panel, "noiseAllowed")
        const row = findChild(panel, "adaptiveLevel")
        const more = row.children.find(item => item.text === bridge.translate("More noise"))
        const less = row.children.find(item => item.text === bridge.translate("Less noise"))
        verify(more?.visible && more.x < slider.x, "More noise belongs on the left")
        verify(less?.visible && less.x > slider.x, "Less noise belongs on the right")
        compare(slider.value, 42)
        for (const [x, level] of [[1, 0], [slider.width / 2, 50], [slider.width - 1, 100]]) {
            mouseClick(slider, x, slider.height / 2)
            tryVerify(() => bridge.state.device.settings.level === level)
            compare(bridge.state.savedControls.level, level)
            compare(slider.value, level)
            compare(bridge.settings.mode, 4)
        }
    }
    function test_buttons() {
        mouseClick(findChild(panel, "preferences"))
        tryCompare(panel, "preferences", true)
        tryVerify(() => findChild(panel,"openAudio").visible)
        verify(panel.implicitHeight <= 562)
        waitForRendering(panel, 250)
        mouseClick(findChild(panel, "preferences"))
        tryCompare(panel, "preferences", false)
        waitForRendering(panel, 250)
        mouseClick(findChild(panel, "mode2"))
        tryVerify(() => bridge.settings.mode === 2)
        waitForRendering(panel, 250)
        mouseClick(findChild(panel, "pause"))
        tryVerify(() => !bridge.state.pause)
    }
    function test_command_error_survives_unrelated_updates() {
        bridge.send("mode", 99)
        tryVerify(() => bridge.failure.length > 0)
        const message = bridge.failure
        bridge.call("Set", ["volume", "77"], () => {})
        tryVerify(() => bridge.state.volume === 77)
        compare(bridge.failure, message)
        bridge.send("volume", 62)
        tryCompare(bridge, "failure", "")
    }
    function test_commands() {
        compare(bridge.state.device.levels[0], 86)
        bridge.send("mode", 3)
        tryVerify(() => bridge.settings.mode === 3)
        bridge.send("mode", 4)
        tryVerify(() => bridge.settings.mode === 4)
    }
}
