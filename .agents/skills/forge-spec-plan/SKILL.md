---
name: forge-spec-plan
description: Plan a nontrivial Forge change that affects lifecycle, storage, monitoring, public behavior or architectural boundaries. Skip routine edits and straightforward internal fixes.
---
# Plan a change

The result is a short plan, or a proposal waiting for a decision. It is not code.

1. **Find the ground.** Name the issue or request, its acceptance criteria, the requirement it touches ([R1 to R10](../../../docs/product/requirements.md)) and the RFC that decides that area today. Read the callers and the tests before choosing files.
2. **Decide whether it needs an accepted RFC.** It does for a new core concept, a significant architectural change, a foundational technology or structural dependency, an incompatible command or configuration, licensing or governance. The size of the patch does not matter: renaming a public configuration key is one line and incompatible.
3. **If it needs one and there is none**, write the proposal from the [template](../../../docs/rfcs/TEMPLATE.md), say which decision is pending and stop. Do not implement.
4. **Otherwise, state the plan:**
   - the smallest change, with the files;
   - the invariant that must hold;
   - what happens when it fails halfway;
   - compatibility: configuration, JSON output, history and stored files already on people's machines;
   - the tests, including one for the failure.

Decide routine choices yourself. Ask only about trade-offs a user would notice.

The contracts that changes most often break, with their tests, are in [contracts.md](../forge-review/references/contracts.md).

## Example

> **Request:** a replacement model that never gets ready should not leave the machine without a model.
>
> **Ground:** R3 and R4, RFC-0003. `Forge::start` in `src/lifecycle.rs`; no RFC needed, since the command does not change.
> **Invariant:** after a failed switch, the previous model answers again and the command reports failure.
> **Failure halfway:** the previous model may fail to return too; then the error says both.
> **Tests:** in `tests/lifecycle.rs`, a simulated engine that crashes while loading. The old model is active again, the exit status is not zero and the history has both runs.
