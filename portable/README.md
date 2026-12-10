<!-- SPDX-License-Identifier: Apache-2.0 -->

# Neutral v1 portable implementation plan

Status: accepted release-train baseline

This portable package is the operational release plan for evolving the working
Neutral implementation from `v0.1.0` to `v1.0.0`. It adds project-scale
language infrastructure; it does not recreate v0 or introduce Flow execution,
Editor UX, acquisition, or vocabulary-specific behavior.

The release train and its non-negotiable gates are in [PLAN.md](PLAN.md).
[ARCHITECTURE.md](ARCHITECTURE.md) states the target boundaries, and
[ROADMAP.md](ROADMAP.md) provides the milestone view.

Current development uses `neu "1.0"` and the `/3` capture and artifact pipeline
under the [latest-only policy](../docs/compatibility-policy.md). Use the
[implementation checklist](development/07-IMPLEMENTATION-CHECKLIST.md) for
completed work and open gates, and the [conformance inventory](conformance/README.md)
for the status of each fixture family. Final `v1.0.0` promotion requires the
complete public-boundary evidence and release qualification recorded there.
