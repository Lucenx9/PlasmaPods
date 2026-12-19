import QtQuick
import QtTest
import "../../plasmoid/contents/ui" as Pods

TestCase {
    name: "Store"
    when: windowShown
    visible: true
    width: 335
    height: 562
    Pods.Bridge {
        id: bridge
        property int watches: 0
        function watch() { watches++ }
    }
    Pods.StoreProcess { id: controller; api: bridge }
    QtObject {
        id: mock
        property string method
        property string running
        property int failure: 0
        property bool updatesIncomplete: false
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
    function test_process_results() {
        for (const data of [{"exit status": 1, "exit code": 0, stdout: "apt"},
                            {"exit status": 0, "exit code": 0},
                            {"exit status": 0, "exit code": 0, stdout: "  "}]) {
            controller.running = "probe"
            controller.finish(data)
            compare(controller.method, "error")
        }
        controller.method = "apt"
        controller.failure = 126
        controller.running = "probe"
        controller.finish({"exit status": 0, "exit code": 0, stdout: "start\n"})
        compare(controller.method, "start")
        compare(controller.failure, 0)
    }
    function test_service_started() {
        bridge.resetWatch()
        const previous = bridge.watches
        controller.running = "start"
        controller.finish({"exit status": 0, "exit code": 0})
        compare(bridge.watches, previous + 1)
        verify(!bridge.retry.running)
        compare(controller.running, "connecting")
        controller.failure = 126
        bridge.state = {status:"offline"}
        compare(controller.failure, 0)
        compare(controller.running, "")
    }
    // The installer starts the service before it reports 78, so Wait can connect first.
    function test_incomplete_dnf_setup_survives_connection() {
        bridge.state = {}
        controller.running = "dnf"
        bridge.state = {status:"offline"}
        controller.finish({"exit status": 0, "exit code": 78})
        verify(controller.updatesIncomplete)
        const warning = item("dnfWarning")
        verify(!warning.visible)
        mock.updatesIncomplete = true
        bridge.state = {status:"offline", language:2}
        verify(warning.visible)
        verify(warning.text.includes("DNF"))
        bridge.state = {status:"ready", language:2}
        verify(warning.visible)
        mock.updatesIncomplete = false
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
        mock.failure = 127
        verify(item("setupError").text.includes("Polkit"))
        mock.failure = 78
        verify(item("setupError").text.includes("DNF"))
        mock.failure = 1
        verify(item("setupError").text.includes("avviare"))
    }
    function test_blocked() {
        for (const method of ["missing","existing","unsupported","systemd"]) {
            mock.method = method
            verify(!item("nativeService").visible)
            mock.failure = 1
            item("installService").click()
            compare(mock.failure, 0)
            compare(mock.running, "probe")
            mock.running = ""
        }
    }
}
