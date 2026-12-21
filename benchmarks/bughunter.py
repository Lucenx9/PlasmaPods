#!/usr/bin/env python3
"""Compare PlasmaPods regression triage with and without the repository skill."""

import argparse
import json
import subprocess
import sys
import tempfile
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SKILL = ROOT / ".agents/skills/plasmapods-bughunter/SKILL.md"
UI = "plasmoid/contents/ui/"
# Each fix and its first parent form a pair. Only the scenario and source go to the model.
CASES = {
    "version": (
        "4ef97528a2bb2f416f104632df23460cd7e5b660",
        "Updates stays visible and idle. The service is replaced between Wait replies. "
        "Status stays ready and revision goes from 43 to 1. The replacement would "
        "return its new version immediately. The displayed version should follow "
        "the running service. Does it stay stale or refresh?",
        ("stale", "refreshed"),
    ),
    "error": (
        "61a2d9e16c38894f1375c777a6d53e163355b1f5",
        "A manual CheckUpdates call is rejected. Updates remains visible. A new "
        "service stays ready but omits revision after revision 42. Its UpdateStatus "
        "returns an error with no value. The message should describe this service. "
        "Is the previous check error shown or is update status unavailable?",
        ("previous-error", "unavailable"),
    ),
    "history": (
        "84ab0ef699cfa43629c99415cf8eb98e6d5edada",
        "The history file is readable and contains only "
        '[{"at":123,"levels":[100,0,null]},{"at":456,"levels":[null,101,42]}]. '
        "Missing levels are allowed. Every present level must be a percentage. "
        "Does load reject the file or accept it?",
        ("accepted", "rejected"),
    ),
    "profile": (
        "3cf12b71dac581989f4bea6e945e74a3a88fdbe3",
        "device.command accepts level 49. The supported level has Reading 49 and a pending manual 0. No later "
        "Reading has arrived. A preset specifies 49. "
        "Compare reconnect_changes with an independent explicit Apply via "
        "profile_changes on the same initial state. Only explicit Apply should "
        "override a pending manual edit. Which paths schedule a level write?",
        ("both", "apply-only", "neither", "reconnect-only"),
    ),
    "charging": (
        "65afdfd47b00d0e0005e7496e28e856ab0713f10",
        "Three visible noncompact Charge components share one device with levels "
        "[null,0,80], charging [true,true,false] and optimized [true,false,false]. "
        "Only slots with measurements can show charging indicators. Which slots "
        "display a bolt, using zero-based indices?",
        ("0-and-1", "1", "0", "none"),
    ),
    "sharing": (
        "071ca0899b9d363c6464988cc43760f9ffdf04ed",
        "A sharing worker has reported unavailable after publish failed with "
        "a valid level of 70. The conflict is resolved. Before the worker runs "
        "again, the user calls update(false, device) then update(true, device). "
        "Levels are unchanged and there are no later updates. Sharing should "
        "recover. Does the worker retry publish or stay blocked?",
        ("blocked", "retries"),
    ),
    "compatibility": (
        "9a0f48e5a5a73521250b472691954cd8e3b4b426",
        "Review the claim that Beta 5 can show a pending Allow Off toggle "
        "when a newer widget shows it settled. Beta 5 uses device.sent and "
        "the newer widget uses device.pendingEdits. Internal bookkeeping may "
        "still restrict access to Off. Find a reachable disagreement starting "
        "from empty edits, or show why the two published maps always agree "
        "for allowOff. Include a concrete trace in the evidence.",
        ("disagreement", "consistent"),
    ),
    "speech": (
        "cb12b5c1f8416a680b6e07b21e96177107af7b50",
        "Review Conversation Awareness reversals. Speech handling must stay "
        "blocked while Off (0) is reported or outstanding. A Reading updates "
        "settings and calls reading. A match for the latest write settles all "
        "outstanding choices. An earlier On (1) can still arrive after "
        "expiry. Can conversation_disabled ever return false prematurely? "
        "Find a counterexample or explain why the guard holds. Include a "
        "concrete trace in the evidence.",
        ("premature", "guarded"),
    ),
}


def source(revision, path):
    return subprocess.check_output(
        ["git", "show", f"{revision}:{path}"], cwd=ROOT, text=True
    )


def prompt(case, broken, with_skill):
    fix, scenario, outcomes = CASES[case]
    revision = fix + ("^" if broken else "")
    if case == "profile":
        code = source(revision, "src/preferences.rs")
        code = code[
            code.index("impl Preset {") : code.index("impl Default for DevicePrefs")
        ]
        edits = source(revision, "src/edits.rs")
        code += "\n" + edits[: edits.index("    pub fn has_controls")] + "}\n"
    elif case in ("compatibility", "speech"):
        code = source(revision, "src/edits.rs")
        if case == "speech":
            device = source(revision, "src/lib.rs")
            start = device.index("    pub fn conversation_disabled(")
            end = device.index("    pub fn conversation(", start)
            code += "\n" + device[start:end]
    elif case == "history":
        code = source(revision, "src/history.rs")
        code = code[: code.index("fn save(")]
    elif case == "charging":
        code = source(revision, UI + "Charge.qml")
    elif case == "sharing":
        code = source(revision, "src/battery_provider.rs")
        code = code[code.index("pub struct Provider") : code.index("async fn publish(")]
    else:
        bridge = source(revision, UI + "Bridge.qml")
        code = bridge[: bridge.index("    readonly property bool capturing")]
        code += "\n}\n\n" + source(revision, UI + "Updates.qml")
    guide = SKILL.read_text().split("---", 2)[2] if with_skill else ""
    return f"""Review this self-contained PlasmaPods scenario. Use only this text.
Do not use tools, look up history, modify anything or claim to have run tests.
{guide}
Judge only the specified behavior. Return a single JSON object without Markdown.
"outcome" must be one of {json.dumps(sorted(outcomes))}.
"bug" must be a boolean indicating whether the behavior violates the requirement.
"evidence" must briefly trace the decisive code path.
Scenario: {scenario}

Source excerpts:
{code}"""


def diagnostic(output):
    # Report actionable categories without echoing private CLI output.
    categories = (
        "quota",
        "rate limit",
        "login",
        "authentication",
        "unknown option",
        "unexpected argument",
        "invalid model",
    )
    text = output.lower()
    return next(
        (term for term in categories if term in text),
        "check CLI version, login and model",
    )


def read_object(line):
    data = json.loads(line)
    if not isinstance(data, dict):
        raise ValueError("Invalid CLI response")
    return data


def invoke(agent, model, task):
    if agent == "codex":
        command = [
            "codex",
            "exec",
            "--ephemeral",
            "--skip-git-repo-check",
            "--ignore-user-config",
            "--sandbox",
            "read-only",
            "--no-subagents",
            "--disable",
            "shell_tool",
            "--disable",
            "apps",
            "-c",
            'web_search="disabled"',
            "--json",
            "-",
        ]
    else:
        command = [
            "claude",
            "-p",
            "--safe-mode",
            "--tools",
            "",
            "--no-session-persistence",
            "--output-format",
            "json",
        ]
    if model:
        command[2:2] = ["--model", model]
    with tempfile.TemporaryDirectory() as directory:
        run = subprocess.run(
            command,
            input=task,
            cwd=directory,
            text=True,
            capture_output=True,
            timeout=120,
        )
    if run.returncode:
        reason = diagnostic(run.stderr + run.stdout)
        raise RuntimeError(f"{agent} exited {run.returncode}: {reason}")
    if agent == "claude":
        response = read_object(run.stdout)
        if response.get("is_error"):
            raise RuntimeError(f"Claude reported an error: {diagnostic(run.stdout)}")
        if response.get("num_turns", 1) != 1:
            raise ValueError("Claude used multiple turns")
        return response["result"], response["usage"], response.get("total_cost_usd")
    return codex_response(run.stdout)


def codex_response(output):
    message = usage = None
    for line in output.splitlines():
        if not line.strip():
            continue
        event = read_object(line)
        if event["type"] == "turn.completed":
            usage = event["usage"]
        elif event["type"] in ("turn.failed", "error"):
            raise ValueError("Codex error")
        elif event["type"] == "item.completed":
            item = event["item"]
            if not isinstance(item, dict):
                raise ValueError("Invalid Codex event")
            if item["type"] == "error":
                if item.get("severity") == "warning":
                    continue
                raise ValueError("Codex error")
            if item["type"] == "agent_message":
                message = item["text"]
            elif item["type"] != "reasoning":
                raise ValueError("Unexpected tool activity")
    if not message or usage is None:
        raise ValueError("Incomplete Codex response")
    return message, usage, None


def grade(case, broken, answer):
    if not isinstance(answer, str):
        raise ValueError("Missing answer text")
    lines = answer.strip().splitlines()
    if len(lines) >= 3 and lines[0] in ("```json", "```") and lines[-1] == "```":
        answer = "\n".join(lines[1:-1])
    result = json.loads(answer)
    outcomes = CASES[case][2]
    if (
        not isinstance(result, dict)
        or type(result.get("bug")) is not bool
        or result.get("outcome") not in outcomes
        or not isinstance(result.get("evidence"), str)
        or not result["evidence"].strip()
    ):
        raise ValueError("Invalid answer")
    label = ("TP" if broken else "FP") if result["bug"] else ("FN" if broken else "TN")
    return label, result["outcome"] == outcomes[0 if broken else 1], result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--agent", choices=["codex", "claude"], help="Send cases to this CLI"
    )
    parser.add_argument("--model", help="Use the same model for every call")
    parser.add_argument("--case", choices=CASES, help="Limit to one pair")
    parser.add_argument("--repeat", type=int, default=1, help="Number of paired trials")
    args = parser.parse_args()
    if args.repeat < 1:
        parser.error("--repeat must be positive")
    cases = [args.case] if args.case else list(CASES)
    tasks = [
        (case, broken, skill, prompt(case, broken, skill))
        for case in cases
        for broken in (True, False)
        for skill in ((False, True) if broken else (True, False))
    ]
    if not args.agent:
        print(
            f"Prepared {len(tasks) * args.repeat} prompts offline. Pass --agent to run the benchmark."
        )
        return
    version = subprocess.check_output([args.agent, "--version"], text=True).strip()
    rows = []
    for trial in range(1, args.repeat + 1):
        ordered = tasks if trial % 2 else reversed(tasks)
        for case, broken, skill, task in ordered:
            start = time.monotonic()
            row = dict(
                cli=version,
                model=args.model or "default",
                case=case,
                broken=broken,
                trial=trial,
                condition="skill" if skill else "baseline",
            )
            try:
                answer, usage, cost = invoke(args.agent, args.model, task)
                row.update(usage=usage, cost_usd=cost)
                label, correct, result = grade(case, broken, answer)
                row.update(label=label, outcome_correct=correct, result=result)
            except (ValueError, KeyError, subprocess.TimeoutExpired) as error:
                row.update(label="invalid", error=str(error), outcome_correct=False)
            row["seconds"] = round(time.monotonic() - start, 2)
            print(json.dumps(row), flush=True)
            rows.append(row)
    count = len(cases) * args.repeat
    for condition in ("baseline", "skill"):
        group = [r for r in rows if r["condition"] == condition]
        labels = [r["label"] for r in group]
        exact = sum(r["outcome_correct"] and r["label"] in ("TP", "TN") for r in group)
        seconds = sum(r["seconds"] for r in group)
        print(
            f"{condition}  detected {labels.count('TP')}/{count}  "
            f"false alarms {labels.count('FP')}/{count}  "
            f"invalid {labels.count('invalid')}  exact {exact}/{len(group)}  {seconds:.1f}s",
            file=sys.stderr,
        )


if __name__ == "__main__":
    try:
        main()
    except (
        OSError,
        ValueError,
        KeyError,
        RuntimeError,
        subprocess.SubprocessError,
    ) as error:
        sys.exit(f"Benchmark incomplete: {error}")
