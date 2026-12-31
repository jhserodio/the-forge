---
name: forge-review
description: Review a proposed Forge change or prepare a PR readiness report. Check project policy, English, correctness, security, compatibility, tests and relevant performance evidence. Do not approve or merge.
---
# Review a change

The result is a report. Do not fix, sign, approve or merge.

1. **Get the whole change.** Compare with the merge base of the target branch, not with its tip. Before a commit, include staged, unstaged and untracked files. Look at the commits separately: subject, language, sign-off and attribution.

   ```sh
   git diff "$(git merge-base main HEAD)"
   git status --short
   git log --format='%h %an%n%B' main..HEAD
   ```

2. **Check what it promises.** Tie each acceptance criterion to a test or to something you observed. Go through the failure paths in [contracts.md](references/contracts.md) for the areas it touches. For a fixed bug, show that the new test fails without the fix when you can, in a separate worktree.
3. **Check the rest:**
   - `make check` and `make test`, run by you, not taken from the description;
   - English in everything that changed, including messages, workflow steps, fixtures and commits. `make language` gives hints, and misses some. Names, exact external data and protocol values stay as they are;
   - an accepted RFC when one is needed, and documents and changelog up to date;
   - compatibility of configuration, JSON output and stored files;
   - processes started without a shell, endpoints on loopback, no prompt or secret stored;
   - licenses of new dependencies;
   - evidence for any claim of speed, as in the `forge-performance` skill.
4. **Report each finding** with severity, `file:line` or the metadata field, what happens, the consequence and a concrete correction. Read around the line before reporting: a finding that you did not confirm is a question. Report a vulnerability in private, as in [SECURITY.md](../../../SECURITY.md).
5. **End with one verdict**, the first that applies, and the next action:

| Verdict | Meaning |
| --- | --- |
| BLOCK | Confirmed defect, breach of policy, failed required check or missing mandatory evidence |
| INCOMPLETE | A required check could not be run or inspected |
| WARN | A concern with evidence that does not block |
| PASS | Every applicable check verified, and no open finding |

Mark a check that does not apply as N/A, with the reason. Say what was covered. Say that it is a self-review when the same agent or person wrote the change. PASS gives no authority to merge.

A missing sign-off is for the contributor to solve: never add it. It blocks a pull request. On a branch that was not published yet, report it as WARN, still pending.

For a pull request, use the sections of the [template](../../../.github/PULL_REQUEST_TEMPLATE.md).

## Example of a finding

> **BLOCK** · `.github/workflows/ci.yml:18` · The step prints "Falha ao instalar" when the toolchain is missing. Project output is in English, and an outside contributor could not act on it. Use "Could not install the toolchain". <!-- language-data: example of a finding -->
