# Automated checks and distribution
Status: resolved

Base dcf2a3e. Prepare Lucenx9/PlasmaPods for multiple autonomous bug fixers, on integration branch automation/agent-checks. Preserve bilingual Plasma 6 UX and the reference Pro 2. Agents take scoped issues, submit small pull requests with regression evidence and wait for automated checks. Never grant a PR write credentials, auto-run arbitrary issue text, start agents on issue submission or publish a beta during setup. Keep manual release tags and admin recovery.

1. Reproducible Rust, isolated smoke and regression tests, CI on Debian, Arch and Fedora, cross-check versions, translations, shell and workflow files. CodeScene before committing Rust, audit dependencies and enable GitHub security tools. Concurrency and merge gates must fail closed.
2. Repeatable installs, updates and removal, dependency preflight, tar, deb, rpm, Arch recipe and tag-driven checksummed prereleases with provenance and notes.
3. English and Italian getting started, branding, actual demo visuals and compatibility reporting. Security and contribution policy, issue forms, PR template, triage labels and agent runbook.
4. Test boundaries approved by the owner include protocol bytes, isolated D-Bus, widget interaction and layout, temporary installs and removal, local PR fixtures and isolated packages. No live hardware, system installation or desktop settings. All checks must run without secrets from forks.
