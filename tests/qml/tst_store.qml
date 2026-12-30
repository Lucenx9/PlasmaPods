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
    Pods.StoreProcess {
        id: controller
        api: bridge
        function execute() {} // Supply process results without running the installer.
    }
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
    function cleanup() {
        panel.store = mock
        controller.running = ""
        controller.updatesIncomplete = false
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
    function test_no_service_after_install() {
        panel.store = controller
        controller.method = "apt"
        controller.run("apt")
        controller.finish({"exit status": 0, "exit code": 0})
        compare(controller.running, "connecting")
        const interval = controller.timeout.interval
        controller.timeout.interval = 10
        tryCompare(controller, "running", "probe")
        controller.timeout.interval = interval
        controller.finish({"exit status": 0, "exit code": 0, stdout: "start"})
        verify(item("setupError").visible)
        compare(item("setupError").text, bridge.translate("The service could not start. Try again or check the guide."))
        verify(item("installService").enabled)
        bridge.state = {status:"offline"}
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
    function test_incomplete_dnf_setup_survives_connection_data() {
        return [{tag:"connected first", connected:true}, {tag:"start service", connected:false}]
    }
    function test_incomplete_dnf_setup_survives_connection(data) {
        controller.run("dnf")
        if (data.connected) bridge.state = {status:"offline"}
        controller.finish({"exit status":0, "exit code":78})
        if (!data.connected) {
            compare(controller.running, "probe")
            controller.finish({"exit status":0, "exit code":0, stdout:"start"})
            controller.run("start")
            bridge.state = {status:"offline"}
            controller.finish({"exit status":0, "exit code":0})
        }
        panel.store = controller
        const warning = item("dnfWarning")
        verify(warning.visible)
        verify(warning.text.includes("DNF"))
        bridge.state = {status:"ready", language:2}
        verify(warning.visible)
    }
    function test_warning_after_dismissal() {
        bridge.state = {status:"offline"}
        panel.store = controller
        for (let i = 0; i < 2; ++i) {
            controller.run("dnf")
            controller.finish({"exit status":0, "exit code":78})
            const warning = item("dnfWarning")
            verify(warning.visible, "attempt " + i)
            warning.visible = false // Kirigami closes the message this way.
            verify(!warning.visible)
        }
    }
    function test_unrelated_exit_code_is_not_a_dnf_warning() {
        controller.run("user")
        controller.finish({"exit status":0, "exit code":78})
        verify(!controller.updatesIncomplete)
        compare(controller.failure, 1)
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
    function test_held_install_data() {
        return [{tag:"keyboard"}, {tag:"mouse", mouse:true}, {tag:"service", appeared:true},
                {tag:"action", changed:true}]
    }
    function test_held_install(data) {
        bridge.resetWatch()
        const button = item("installService")
        verify(waitForPolish(panel.Window.window))
        button.forceActiveFocus(Qt.TabFocusReason)
        if (data.mouse) mousePress(button)
        else keyPress(Qt.Key_Space)
        verify(button.pressed)
        if (data.appeared) bridge.state = {status:"offline"}
        else if (data.changed) mock.method = "start"
        else bridge.resetWatch()
        if (data.mouse) mouseRelease(button)
        else keyRelease(Qt.Key_Space)
        compare(mock.running, data.appeared || data.changed ? "" : "apt")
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
    function test_hidden_guide_ignores_keys() {
        mock.failure = 1
        const guide = item("installGuide")
        verify(guide.visible && guide.enabled)
        guide.forceActiveFocus(Qt.TabFocusReason)
        verify(guide.activeFocus)
        mock.running = "apt"
        verify(!guide.visible)
        keyPress(Qt.Key_Space)
        const pressed = guide.down
        if (!pressed) keyRelease(Qt.Key_Space)
        verify(!pressed, "Hidden installation guide reacted to Space")
        verify(!guide.activeFocus)
    }
}
