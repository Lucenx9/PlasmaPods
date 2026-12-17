import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "Store"
    when: windowShown
    visible: true
    width: 335
    height: 562
    Pods.Bridge { id: bridge; function watch() {} }
    QtObject {
        id: mock
        property string method
        property string running
        property int failure: 0
        function run(action) { running = action }
    }
    Pods.Panel { id: panel; api: bridge; store: mock; anchors.fill: parent }
    function item(name) { return findChild(panel, name) }
    function init() {
        bridge.state = {language:2}
        mock.method = "apt"
        mock.failure = 0
        mock.running = ""
    }
    function test_default_data() {
        return ["apt","dnf","pacman","user","start"].map(method => ({tag:method, method}))
    }
    function test_default(data) {
        mock.method = data.method
        const button = item("installService")
        verify(button.visible && button.enabled)
        compare(item("nativeService").visible, !["start","user"].includes(data.method))
        button.forceActiveFocus(Qt.TabFocusReason)
        keyClick(Qt.Key_Space)
        compare(mock.running, data.method)
        verify(!button.enabled)
    }
    function test_accessible_selection() {
        const personal = item("userService")
        const system = item("nativeService")
        personal.Accessible.pressAction()
        verify(personal.checked && !system.checked)
        system.Accessible.toggleAction()
        verify(system.checked && !personal.checked)
        personal.Accessible.toggleAction()
        item("installService").click()
        compare(mock.running, "user")
        system.Accessible.pressAction()
        verify(personal.checked && !system.checked)
        mock.running = ""
        system.click()
    }
    function test_opt_out_and_recovery() {
        item("userService").click()
        item("installService").click()
        compare(mock.running, "user")
        mock.running = ""
        mock.failure = 126
        verify(item("setupError").text.includes("annullata"))
        verify(item("installService").enabled)
        bridge.state = {status:"offline"}
        verify(item("offlineUpdates").visible)
        verify(!item("installService")?.visible)
    }
    function test_no_pkexec_and_incomplete_install() {
        mock.method = "apt-no-pkexec"
        verify(!item("nativeService").visible)
        item("installService").click()
        compare(mock.running, "user")
        mock.running = ""
        mock.method = "start"
        mock.failure = 78
        verify(item("setupError").text.includes("DNF"))
        mock.failure = 1
        verify(item("setupError").text.includes("avviare"))
    }
    function test_blocked() {
        for (const method of ["missing","existing","unsupported"]) {
            mock.method = method
            verify(!item("nativeService").visible)
            item("installService").click()
            compare(mock.running, "probe")
            mock.running = ""
        }
    }
}
