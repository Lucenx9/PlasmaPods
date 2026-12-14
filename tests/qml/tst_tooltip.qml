import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "PanelTooltip"
    Pods.Bridge {
        id: bridge
        function watch() {}
    }

    function test_charging_is_per_component_and_requires_a_level() {
        const device = {levels:[0,80,null], charging:[true,false,true], optimized:[false,true,true]}
        bridge.state = {status:"ready", current:"buds", language:1, device}
        compare(bridge.batteryTooltip, "Left 0% · Charging\nRight 80% · Optimized\nCase —")
        bridge.state = {status:"ready", current:"buds", language:2, device, hdMic:"active"}
        compare(bridge.captureStatus, "Microfono in uso")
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
