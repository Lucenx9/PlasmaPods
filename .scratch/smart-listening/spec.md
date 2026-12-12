# Smart listening and charge
Status: resolved

## Problem Statement
Base 19d6c05. Missing optimized charging reports hide real battery levels. Users want to adapt playback to their surroundings, see the case status, and automate common actions from Plasma.

## Solution
Keep design A and C, the Coppia icon and the bilingual widget. Build on existing per-device explicit consent, confirmed reports and the isolated demo.

## User Stories
1. As a listener I want optimized charging identified, the charge retained and a supported toggle without false confirmations.
2. As a listener I want additional reported firmware versions without disclosing serial numbers.
3. As a listener I want to pause on one removal, on last removal, or never and optionally resume only what we paused.
4. As a listener I want relative conversational volume or playback pause as well as today's cap.
5. As a listener I want a discrete animated lid-open popup and timestamped last BLE battery values even while offline.
6. As a listener I want to save, apply and delete Music, Work, Travel and Gaming profiles per pair.
7. As a listener I want to opt into rules for the active audio application, preserve manual overrides and avoid changes on ambiguous streams.
8. As a listener I want opt-in local battery history with per-bud consumption and a conditional runtime estimate, with deletion.
9. As a user I want a CLI for status, listening commands and profiles and privacy-preserving diagnostics from the widget and terminal.
10. As a user I want a concrete feasibility assessment and isolated proof of concept for high quality simultaneous microphone and playback and KDE Connect handoff.

## Implementation Decisions
The Rust service owns sessions, storage and decisions. No automatic device writes without opt-in. The widget and CLI use the session bus. BLE data cannot authorize commands or replace live readings. Keep optional hardware research isolated from normal builds.

## Testing Decisions
Protocol byte fixtures for parsing, private D-Bus service and simulated player and Bluetooth tests for commands, Qt Quick for interaction and layout in English and Italian. Use these previously approved boundaries. No physical radio, mic or live desktop settings. Check the package in a temporary home. Verify CodeScene and request independent Opus 5.5 High review.

## Out of Scope
Actual headset capture, system identity changes, audio server restarts, live installation and publication. Experiments on spatial audio, hearing controls, head gestures and advanced multipoint stay separate.
