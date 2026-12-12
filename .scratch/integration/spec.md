# AirPods controls, Plasma integration and proximity
Base ceaf122. Integrate the three proposed milestones into one local branch.
1. Device settings for supported models, including listening mode cycle, press timing, swipe enable/interval, chime, Max crown and call controls. Use the actual wire format, show unknown and unconfirmed values, never guess a command. Offer alerts at 20 and 10 percent.
2. Global shortcuts, mode OSD, explicit choice of default audio output, individual wearing/case status, optional restore of chosen settings on reconnect. Check feasibility of exposing batteries to PowerDevil.
3. Opt-in proximity for paired devices using KWallet, a native popup with available readings, optional per-device connect and recovery on resume. No speculative state or silent writes to devices. No real radio tests.
Experimental research (head gestures, sleep, spatial audio, multipoint and transparency tuning) is separate from the shippable milestones. Document blockers and ship only supported controls.
Tests at the approved boundaries: protocol fixtures for parsing and commands, isolated D-Bus for service state, Qt Quick for interaction and layout in English and Italian. These cannot validate hardware behavior. Follow AGENTS and ADR 0001. No push or live installation during development.
