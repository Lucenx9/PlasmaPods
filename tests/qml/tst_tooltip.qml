import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "PanelTooltip"
    Pods.Bridge {
        id: bridge
        function watch() {}
    }

    function test_offline_reading_has_a_time_and_never_drives_the_panel() {
        const seenAt = Date.now() - 60000
        const time = Qt.formatDateTime(new Date(seenAt), "HH:mm:ss")
        const sample = {seenAt, levels:[0,82,null], charging:[true,false,false]}
        const offline = {status:"offline", current:"one", indicator:true, language:1,
                         pairs:[{id:"one", name:"Buds"}], nearby:{one:sample}}
        bridge.state = offline
        compare(bridge.batteryTooltip, "Last BLE reading · " + time + "\nLeft 0% · Charging\nRight 82%\nCase —")
        compare(bridge.tooltipTitle, "Buds")
        compare(bridge.panelLevel, -1)
        verify(!bridge.ready)
        bridge.state = Object.assign({}, offline, {language:2})
        compare(bridge.batteryTooltip, "Ultima lettura BLE · " + time + "\nSinistro 0% · In carica\nDestro 82%\nCustodia —")
    }

    function test_latest_nearby_pair_keeps_its_own_name_and_levels() {
        const pairs = [{id:"one", name:"Buds"}, {id:"two", name:"Buds"}]
        const seenAt = Date.now() - 10000
        const one = {seenAt:seenAt - 5000, levels:[15,null,55]}
        const two = {seenAt, levels:[null,87,31]}
        const offline = {status:"multiple", language:1, current:null, pairs, nearby:{one,two}}
        bridge.state = offline
        compare(bridge.tooltipTitle, "Buds (2)")
        verify(bridge.batteryTooltip.endsWith("\nLeft —\nRight 87%\nCase 31%"))
        bridge.state = Object.assign({}, offline, {pairs:[pairs[1], pairs[0]]})
        compare(bridge.tooltipTitle, "Buds (1)")
        verify(bridge.batteryTooltip.endsWith("\nLeft —\nRight 87%\nCase 31%"))
        bridge.state = Object.assign({}, offline, {nearby:{one}})
        compare(bridge.tooltipTitle, "Buds (1)")
        verify(bridge.batteryTooltip.endsWith("\nLeft 15%\nRight —\nCase 55%"))
        bridge.state = Object.assign({}, offline, {nearby:{}})
        compare(bridge.tooltipTitle, "PlasmaPods")
        compare(bridge.batteryTooltip, "Open PlasmaPods")
    }

    function test_nearby_opt_ins_scale_with_the_list() {
        const pairs = []
        const nearby = {}
        const ids = []
        let reads = 0
        for (let i = 0; i < 100; ++i) {
            const id = "pair" + i
            pairs.push({id, name:"Buds " + i})
            nearby[id] = {seenAt:i + 1, levels:[i]}
            // Count list reads instead of timing a refresh. The newest pair opted out.
            if (i < 99)
                Object.defineProperty(ids, i, {get() { ++reads; return id }})
        }
        bridge.state = {status:"multiple", pairs, nearby, nearby_ids:ids, revision:8}
        compare(bridge.tooltipTitle, "Buds 98")
        verify(reads < 10 * ids.length, reads + " opt-in reads")
        bridge.state = {status:"multiple", pairs, nearby, nearby_ids:["pair0"], revision:1}
        compare(bridge.tooltipTitle, "Buds 0")
        bridge.state = {}
        compare(bridge.nearbyTooltip, null)
        bridge.state = {status:"multiple", pairs, nearby, nearby_ids:[], revision:1}
        compare(bridge.nearbyTooltip, null)
    }

    function test_pair_labels_scale_with_the_list() {
        // Count alias reads so this guards the work per refresh on any CPU.
        let reads = 0
        const pairs = []
        for (let i = 0; i < 600; ++i) {
            const alias = "Buds " + i
            pairs.push({id:String(i), get name() { ++reads; return alias }})
        }
        bridge.state = {status:"ready", current:"0", name:"Pods", pairs}
        compare(bridge.tooltipTitle, "Pods")
        for (let i = 0; i < pairs.length; ++i)
            compare(bridge.pairName(i), "Buds " + i)
        verify(reads < 10 * pairs.length, reads + " alias reads")
    }

    SignalSpy { id: nameChanges; target: bridge; signalName: "currentPairNameChanged" }

    function test_aliases_change_across_restart_and_disconnect() {
        const one = {id:"one", name:"__proto__"}
        const two = {id:"two", name:"__proto__"}
        const literal = {id:"three", name:"__proto__ (1)"}
        const ready = {status:"ready", current:"one", name:"Buds", revision:8, pairs:[one, two, literal]}
        bridge.state = ready
        compare(bridge.tooltipTitle, "Buds (#1)")
        compare(bridge.pairName(2), "__proto__ (1)")
        const renamed = [one, two, {id:"three", name:"Buds (1)"}]
        bridge.state = Object.assign({}, ready, {revision:1, pairs:renamed})
        compare(bridge.tooltipTitle, "__proto__ (1)")
        nameChanges.clear()
        bridge.state = {status:"ready", revision:2, current:"two", name:"Work", pairs:[one, {id:"two", name:"Work"}]}
        compare(bridge.currentPairName, "Work")
        compare(nameChanges.count, 1)
        bridge.state = {status:"offline", pairs:[two, one], nearby:{one:{seenAt:1, levels:[]}}}
        compare(bridge.tooltipTitle, "__proto__ (2)")
        bridge.state = {}
        compare(bridge.pairName(0), "")
        compare(bridge.currentPairName, "")
    }

    function test_reconnect_keeps_the_numbered_pair_and_only_live_levels() {
        const pairs = [{id:"one", name:"Buds"}, {id:"two", name:"Buds"}]
        const nearby = {two:{seenAt:Date.now(), levels:[47,90,68]}}
        const offline = {status:"offline", language:1, current:"two", pairs, nearby}
        bridge.state = offline
        compare(bridge.tooltipTitle, "Buds (2)")
        verify(bridge.batteryTooltip.endsWith("Case 68%"))
        bridge.state = Object.assign({}, offline, {status:"ready", name:"Buds", device:{levels:[45,88,null]}})
        compare(bridge.tooltipTitle, "Buds (2)")
        compare(bridge.batteryTooltip, "Left 45%\nRight 88%\nCase —")
    }

    function test_reconnect_and_proximity_opt_out() {
        const pairs = [{id:"one", name:"Buds"}, {id:"two", name:"Other"}]
        const seenAt = new Date(2026, 0, 12, 9, 15, 30).getTime()
        const nearby = {one:{seenAt, levels:[30,34,68]}, two:{seenAt:seenAt + 1000, levels:[90,90,95]}}
        const offline = {status:"offline", language:1, current:"one", pairs, nearby, nearby_ids:["one","two"]}
        bridge.state = offline
        compare(bridge.tooltipTitle, "Buds")
        compare(bridge.batteryTooltip, "Last BLE reading · 09:15:30\nLeft 30%\nRight 34%\nCase 68%")
        bridge.state = Object.assign({}, offline, {current:"two"})
        compare(bridge.tooltipTitle, "Other")
        compare(bridge.batteryTooltip, "Last BLE reading · 09:15:31\nLeft 90%\nRight 90%\nCase 95%")
        bridge.state = Object.assign({}, offline, {status:"sync"})
        compare(bridge.batteryTooltip, "Open PlasmaPods")
        bridge.state = Object.assign({}, offline, {status:"ready", name:"Buds", device:{levels:[32,33,null]}})
        compare(bridge.batteryTooltip, "Left 32%\nRight 33%\nCase —")
        bridge.state = Object.assign({}, offline, {nearby_ids:["two"]})
        compare(bridge.batteryTooltip, "Open PlasmaPods")
        bridge.state = Object.assign({}, offline, {nearby:{two:nearby.two}})
        compare(bridge.batteryTooltip, "Open PlasmaPods")
        bridge.state = {}
        compare(bridge.tooltipTitle, "PlasmaPods")
        compare(bridge.batteryTooltip, bridge.translate("Open PlasmaPods"))
    }

    function test_charging_is_per_component_and_requires_a_level() {
        const device = {levels:[0,80,null], charging:[true,false,true], optimized:[false,true,true]}
        bridge.state = {status:"ready", current:"buds", name:"Buds", language:1, device}
        compare(bridge.tooltipTitle, "Buds")
        compare(bridge.batteryTooltip, "Left 0% · Charging\nRight 80% · Optimized\nCase —")
        bridge.state = {status:"ready", current:"buds", name:"Buds", language:2, device, hdMic:"active"}
        compare(bridge.captureStatus, "Microfono in uso")
        compare(bridge.tooltipTitle, "Microfono in uso")
        compare(bridge.batteryTooltip, "Sinistro 0% · In carica\nDestro 80% · Ottimizzata\nCustodia —")
        bridge.state = {status:"ready", current:"buds", language:2, device:{levels:[52,17,100], charging:[false,false,true]}}
        compare(bridge.batteryTooltip, "Sinistro 52%\nDestro 17%\nCustodia 100% · In carica")
    }

    function test_switch_disconnect_and_missing_reports() {
        bridge.state = {status:"ready", current:"max", language:1, device:{headphones:true, levels:[55,80,40], charging:[true]}}
        compare(bridge.batteryTooltip, "Headphones 55% · Charging")
        bridge.state = {status:"offline", current:"max", language:1, device:bridge.state.device}
        compare(bridge.batteryTooltip, "Open PlasmaPods")
        bridge.state = {status:"ready", current:"max", language:1, device:{headphones:true}}
        compare(bridge.batteryTooltip, "Headphones —")
        bridge.state = {status:"ready", current:"buds", language:1, device:{model:{}, levels:[null,0]}}
        compare(bridge.batteryTooltip, "Left —\nRight 0%\nCase —")
        bridge.state = {status:"ready", language:1, device:{}}
        compare(bridge.batteryTooltip, "Open PlasmaPods")
    }
}
